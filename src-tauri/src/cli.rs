//! The agents already installed on this computer (Claude Code, Codex, Antigravity), run once per
//! question through their own command line. The app has no login or API of its own here.
//!
//! How far they go is the mode the user chooses (permit.rs), and each tool is held to it by its
//! own means, not by asking the model. When they only read:
//!  - Claude Code: `--restricted` and only the tools that read and search (`--tools`);
//!  - Codex: its read-only sandbox, with nothing to approve;
//!  - Antigravity: deny rules for this run (its plan mode does not stop a write).
//!
//! When they may do things, they ask over their pipes and wait for what the user says: Claude Code
//! with its own messages, Codex and Antigravity as servers (rpc.rs).
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::engine::lock;
use crate::folders::in_path;
use crate::i18n::tr;
use crate::paths;
use crate::permit::{self, ChatMode, ChatPermit, Permit, PermitKind};
use crate::rpc::Talk;
use crate::usage::{codex_counts, codex_known, Counts};
use crate::util::{read_json, str_at, Result};

/// A tool that has answered gets this long to close by itself.
const EXIT_WAIT: Duration = Duration::from_secs(5);

/// How much the agents think before answering: little, to answer soon.
pub(crate) const EFFORT: &str = "low";

/// Deny rules win over the user's own settings; they last for this run only.
const AGY_READ_ONLY: &str = r#"{"permissions":{"deny":["write_file(*)","command(*)","mcp(*)","execute_url(*)","download_url(*)"]}}"#;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum ChatAgent {
    Claude,
    Codex,
    Gemini,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum StepKind {
    Read,
    Search,
    Run,
    Change,
    Web,
    Note,
    /// Working out where the notes go.
    Filing,
    /// Turning a recording into text.
    Hearing,
    Other,
}

/// What the agent is doing right now.
#[derive(Serialize, Clone, PartialEq, Debug, specta::Type)]
pub struct ChatStep {
    pub kind: StepKind,
    pub detail: String,
}

#[derive(Serialize, Clone, Debug, specta::Type)]
pub struct ChatAgentInfo {
    pub id: ChatAgent,
    pub name: String,
    pub installed: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq, specta::Type)]
pub struct ChatModel {
    pub id: String,
    pub name: String,
}

// ---------------- the installed tools ----------------

/// Numbers in a name, to sort versions ("26.1215.1" after "26.930.2").
fn version_key(name: &str) -> Vec<u64> {
    name.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect()
}

/// The program a VS Code extension carries, from its newest version.
fn in_extension(prefix: &str, sub: &str) -> Option<PathBuf> {
    let dir = paths::get().claude_dir.parent()?.join(".vscode").join("extensions");
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().to_lowercase().starts_with(prefix))
        .map(|e| e.path().join(sub))
        .filter(|p| p.is_file())
        .collect();
    found.sort_by_key(|p| version_key(&p.to_string_lossy()));
    found.pop()
}

impl ChatAgent {
    const ALL: [ChatAgent; 3] = [ChatAgent::Claude, ChatAgent::Codex, ChatAgent::Gemini];

    pub fn name(self) -> &'static str {
        match self {
            ChatAgent::Claude => "Claude Code",
            ChatAgent::Codex => "Codex",
            ChatAgent::Gemini => "Gemini (Antigravity)",
        }
    }

    /// As the pages and the files name it.
    pub fn id(self) -> &'static str {
        match self {
            ChatAgent::Claude => "claude",
            ChatAgent::Codex => "codex",
            ChatAgent::Gemini => "gemini",
        }
    }

    /// The tool's program: the command line if there is one, otherwise the one its VS Code
    /// extension carries.
    pub fn exe(self) -> Option<PathBuf> {
        let home = paths::get().claude_dir.parent();
        match self {
            // Its installer puts it in the PATH, which this process may have read before.
            ChatAgent::Claude => in_path(&["claude.exe", "claude.cmd"])
                .or_else(|| home.map(|h| h.join(r".local\bin\claude.exe")).filter(|p| p.is_file()))
                .or_else(|| in_extension("anthropic.claude-code-", r"resources\native-binary\claude.exe")),
            ChatAgent::Codex => in_path(&["codex.exe", "codex.cmd"]).or_else(|| in_extension("openai.chatgpt-", r"bin\windows-x86_64\codex.exe")),
            ChatAgent::Gemini => in_path(&["agy.exe"]).or_else(|| home.map(|h| h.join(r".gemini\bin\agy.exe")).filter(|p| p.is_file())),
        }
    }

    fn need_exe(self) -> Result<PathBuf> {
        self.exe().ok_or_else(|| format!("{}: {}", self.name(), tr("not found on this computer", "no está en este equipo")).into())
    }
}

pub fn agents() -> Vec<ChatAgentInfo> {
    ChatAgent::ALL.iter().map(|&a| ChatAgentInfo { id: a, name: a.name().into(), installed: a.exe().is_some() }).collect()
}

/// `cmd` without a console window.
pub fn hidden(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

/// Lines of `agy models`: "id<tab>Name".
fn parse_agy_models(out: &str) -> Vec<ChatModel> {
    out.lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(id, name)| ChatModel { id: id.trim().into(), name: name.trim().into() })
        .filter(|m| valid_model(&m.id) && !m.name.is_empty())
        .collect()
}

/// Codex's own list (models_cache.json), the ones it shows.
fn codex_models(v: &Value) -> Vec<ChatModel> {
    let list = v["models"].as_array().cloned().unwrap_or_default();
    list.iter()
        .filter(|m| m["visibility"] == "list")
        .filter_map(|m| {
            let id = m["slug"].as_str()?;
            Some(ChatModel { id: id.into(), name: m["display_name"].as_str().unwrap_or(id).into() })
        })
        .filter(|m| valid_model(&m.id))
        .collect()
}

/// Models to choose from, besides the tool's default.
pub fn models(agent: ChatAgent) -> Vec<ChatModel> {
    match agent {
        // Aliases: Claude Code turns each into the latest model of its kind.
        ChatAgent::Claude => ["Sonnet", "Opus", "Haiku", "Fable"].iter().map(|n| ChatModel { id: n.to_lowercase(), name: (*n).into() }).collect(),
        ChatAgent::Codex => read_json(&paths::get().codex_dir.join("models_cache.json")).map(|v| codex_models(&v)).unwrap_or_default(),
        ChatAgent::Gemini => {
            // It asks its server: once per run of the app is enough.
            static LIST: Mutex<Vec<ChatModel>> = Mutex::new(Vec::new());
            let mut list = lock(&LIST);
            if list.is_empty() {
                if let Some(out) = agent.exe().and_then(|exe| hidden(Command::new(exe).arg("models").stdin(Stdio::null())).output().ok()) {
                    *list = parse_agy_models(&String::from_utf8_lossy(&out.stdout));
                }
            }
            list.clone()
        }
    }
}

/// The model Codex uses when it is not told which: the one in its settings or, without it, the
/// first of its list.
fn codex_default(dir: &Path) -> Option<String> {
    let set = std::fs::read_to_string(dir.join("config.toml")).unwrap_or_default();
    // Before the first table: the others are of a profile or a project.
    let own = set.lines().take_while(|l| !l.trim_start().starts_with('[')).filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == "model");
    let named = own.and_then(|(_, v)| {
        let v = v.trim();
        let quote = v.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        v[1..].split(quote).next().map(str::to_string)
    });
    named.or_else(|| Some(codex_models(&read_json(&dir.join("models_cache.json"))?).first()?.id.clone()))
}

pub fn valid_model(m: &str) -> bool {
    !m.is_empty() && m.len() <= 80 && !m.starts_with('-') && m.chars().all(|c| c.is_ascii_alphanumeric() || "._:-[]/".contains(c))
}

// ---------------- what each tool is run with ----------------

/// Where a tool runs, and with which account.
#[derive(Debug, Clone)]
pub struct Place {
    pub dir: PathBuf,
    /// Other folders it may read.
    pub extra: Vec<PathBuf>,
    /// CLAUDE_CONFIG_DIR / CODEX_HOME of the account; none for the normal one.
    pub vars: Vec<(&'static str, PathBuf)>,
}

pub struct Ask<'a> {
    pub agent: ChatAgent,
    pub place: &'a Place,
    /// "" = the tool's own.
    pub model: &'a str,
    /// What it is. One line without quotes: it travels as an argument, and a .cmd cannot take more.
    pub system: &'a str,
    pub input: &'a str,
    /// The images of the message. `input` names them too, and their folder is one of `place`.
    pub images: &'a [PathBuf],
    /// It may read in the folders of `place` and search the web; if not, it can only answer.
    pub tools: bool,
    /// How far it can go with them.
    pub mode: ChatMode,
}

impl Ask<'_> {
    /// The model that answers, when the tool does not say it.
    fn model_name(&self) -> String {
        if !self.model.is_empty() {
            return self.model.into();
        }
        let home = self.place.vars.iter().find(|v| v.0 == "CODEX_HOME").map_or(&paths::get().codex_dir, |v| &v.1);
        let own = (self.agent == ChatAgent::Codex).then(|| codex_default(home)).flatten();
        own.unwrap_or_else(|| format!("{}-default", self.agent.id()))
    }
}

/// How a question is going.
pub enum Live<'a> {
    /// The process, to be able to stop it.
    Started(u32),
    /// The answer so far.
    Text(&'a str),
    Step(ChatStep),
    /// It asks before doing something, and waits: whether it can.
    Permit(&'a ChatPermit, &'a mut bool),
    /// It has ended, and this is what it has spent with a model, whether it answered or not.
    Used(&'a str, Counts),
}

/// The arguments and what goes in first through stdin.
fn command_line(a: &Ask) -> (Vec<String>, String) {
    if a.mode.acts() && a.agent != ChatAgent::Claude {
        // What it is told goes in later: see `Parser::of`.
        return (vec![if a.agent == ChatAgent::Codex { "app-server" } else { "acp" }.into()], String::new());
    }
    let mut args: Vec<String> = Vec::new();
    let mut add = |xs: &[&str]| args.extend(xs.iter().map(|x| x.to_string()));
    let folders: Vec<String> = if a.tools { a.place.extra.iter().map(|p| p.display().to_string()).collect() } else { Vec::new() };
    let mut input = a.input.to_string();
    match a.agent {
        ChatAgent::Claude => {
            add(&["-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages", "--restricted", "--strict-mcp-config", "--no-session-persistence"]);
            let tools = match (a.tools, a.mode.acts()) {
                (false, _) => "",
                (true, false) => "Read,Grep,Glob,WebSearch",
                (true, true) => "Read,Grep,Glob,WebSearch,Edit,Write,Bash,PowerShell",
            };
            add(&["--tools", tools, "--allowedTools", "WebSearch", "--effort", EFFORT, "--system-prompt", a.system]);
            if a.mode.acts() {
                add(&["--input-format", "stream-json", "--permission-prompt-tool", "stdio"]);
                input = format!("{}\n", json!({ "type": "user", "message": { "role": "user", "content": a.input }, "parent_tool_use_id": null }));
            }
            // To ask is what it does by itself. The changes that need no answer are allowed here
            // (`Parser::claude_asks`): its own mode would also take the ones in .env or the like.
            if a.mode == ChatMode::Auto {
                add(&["--permission-mode", "auto"]);
            }
            for d in &folders {
                add(&["--add-dir", d]);
            }
        }
        ChatAgent::Codex => {
            // Its sandbox reads anywhere: it needs no list of folders. Values that are not TOML
            // are taken as plain text: no quotes to get wrong.
            add(&["exec", "--json", "--ephemeral", "--sandbox", "read-only", "--skip-git-repo-check", "-c", "approval_policy=never"]);
            // Claude Code and Antigravity look at an image by its path; Codex is handed it.
            for i in a.images {
                add(&["--image", &i.display().to_string()]);
            }
            add(&["-c", &format!("model_reasoning_effort={EFFORT}"), "-c", &format!("developer_instructions={}", a.system)]);
        }
        ChatAgent::Gemini => {
            // Its own server: stopping an answer must not take down the shared one.
            add(&["--no-server", "--settings", AGY_READ_ONLY, "--input-format", "stream-json", "--output-format", "stream-json"]);
            // Its models carry their own in the name, and refuse another.
            if a.model.is_empty() {
                add(&["--effort", EFFORT]);
            }
            for d in &folders {
                add(&["--add-dir", d]);
            }
            // It has no option for instructions: they go before the question.
            input = format!("{}\n", json!({ "event": "user", "message": { "content": format!("{}\n\n{}", a.system, a.input) } }));
        }
    }
    if !a.model.is_empty() {
        add(&["--model", a.model]);
    }
    if a.agent == ChatAgent::Codex {
        add(&["-"]);
    }
    (args, input)
}

/// Asks and waits for the whole answer, telling how it goes.
pub fn ask(a: &Ask, live: &mut dyn FnMut(Live)) -> Result<String> {
    let (args, input) = command_line(a);
    let mut child = spawn(&a.agent.need_exe()?, args, a.place)?;
    live(Live::Started(child.id()));
    let stderr = collect_stderr(&mut child);
    let (mut parser, first) = Parser::of(a);
    let (to, lines) = mpsc::channel::<String>();
    if let Some(mut stdin) = child.stdin.take() {
        // Its own thread: a tool that writes before reading everything must not block us.
        std::thread::spawn(move || lines.iter().try_for_each(|l| stdin.write_all(l.as_bytes()).and_then(|()| stdin.flush())));
    }
    let say = |to: &mpsc::Sender<String>, v: Value| drop(to.send(format!("{v}\n")));
    let _ = to.send(input);
    first.into_iter().for_each(|v| say(&to, v));
    // A tool that only answers has all it needs. The others end when there is no one to ask.
    let to = a.mode.acts().then_some(to);
    let (mut text, mut warn, mut end) = (String::new(), String::new(), None);
    if let Some(stdout) = child.stdout.take() {
        let mut r = BufReader::new(stdout);
        let mut buf = Vec::new();
        while end.is_none() && r.read_until(b'\n', &mut buf).is_ok_and(|n| n > 0) {
            for ev in parser.line(&String::from_utf8_lossy(&buf)) {
                match ev {
                    Ev::Fresh => text.clear(),
                    Ev::Text(t) => {
                        text += &t;
                        live(Live::Text(&text));
                    }
                    Ev::Step(s) => live(Live::Step(s)),
                    Ev::Send(v) => to.iter().for_each(|to| say(to, v.clone())),
                    Ev::Permit(p) => {
                        let mut yes = false;
                        live(Live::Permit(&p.shown, &mut yes));
                        if let (false, Some(talk)) = (yes, &mut parser.talk) {
                            talk.refused();
                        }
                        to.iter().for_each(|to| say(to, if yes { p.yes.clone() } else { p.no.clone() }));
                    }
                    Ev::Used(_) => {}
                    Ev::Done(t) => end = Some(Ok(if t.is_empty() { std::mem::take(&mut text) } else { t })),
                    Ev::Fail(e) => end = Some(Err(e)),
                    Ev::Warn(e) => warn = e,
                }
            }
            buf.clear();
        }
        // Keep the pipe open while the tool closes, or it could fail on its last lines.
        std::thread::spawn(move || std::io::copy(&mut r.take(u64::MAX), &mut std::io::sink()));
    }
    drop(to);
    wait(&mut child);
    for (model, c) in parser.spent() {
        live(Live::Used(if model.is_empty() { a.model_name() } else { model }.as_str(), c));
    }
    let err = lock(&stderr).trim().to_string();
    let why = match end {
        Some(Ok(t)) if !t.trim().is_empty() => return Ok(t),
        Some(Err(e)) => e,
        _ => String::new(),
    };
    let why = [why, warn, err].into_iter().find(|s| !s.trim().is_empty());
    Err(why.unwrap_or_else(|| tr("The agent ended without an answer.", "El agente terminó sin responder.").into()).into())
}

/// Starts a tool in `place`, with its account.
fn spawn(exe: &Path, args: Vec<String>, place: &Place) -> Result<Child> {
    let mut cmd = Command::new(exe);
    cmd.args(args).current_dir(&place.dir).env_remove("CLAUDE_CONFIG_DIR").env_remove("CODEX_HOME").envs(place.vars.iter().map(|(k, v)| (*k, v)));
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    hidden(&mut cmd).spawn().map_err(|e| format!("{}: {e}", tr("Could not start the agent", "No se pudo iniciar el agente")).into())
}

/// Lets a tool that has answered close by itself; ends it if it does not.
fn wait(child: &mut Child) {
    let until = Instant::now() + EXIT_WAIT;
    while matches!(child.try_wait(), Ok(None)) {
        if Instant::now() >= until {
            kill_tree(child.id());
            let _ = child.wait();
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// Ends a process and the ones it started (Codex runs commands through PowerShell).
pub fn kill_tree(pid: u32) {
    let _ = hidden(Command::new("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())).status();
}

/// The last lines of what a program writes to stderr.
fn collect_stderr(child: &mut Child) -> Arc<Mutex<String>> {
    let out = Arc::new(Mutex::new(String::new()));
    if let Some(err) = child.stderr.take() {
        let out = out.clone();
        std::thread::spawn(move || {
            let mut r = BufReader::new(err);
            let mut buf = Vec::new();
            while r.read_until(b'\n', &mut buf).is_ok_and(|n| n > 0) {
                let mut o = lock(&out);
                o.push_str(&String::from_utf8_lossy(&buf));
                if o.len() > 4000 {
                    let cut = (o.len() - 2000..o.len()).find(|&i| o.is_char_boundary(i)).unwrap_or(0);
                    o.drain(..cut);
                }
                buf.clear();
            }
        });
    }
    out
}

// ---------------- what each tool prints ----------------

#[derive(PartialEq, Debug)]
pub(crate) enum Ev {
    /// Another message starts: the text before it was a comment on the way.
    Fresh,
    Text(String),
    Step(ChatStep),
    /// Something to tell the tool.
    Send(Value),
    /// It waits for the user.
    Permit(Permit),
    /// All it has spent so far.
    Used(Counts),
    /// The answer is complete; the text is the final one, "" to keep what was read.
    Done(String),
    Fail(String),
    /// A problem that may be recovered from: only shown if there is no answer.
    Warn(String),
}

/// Reads the output of one run, line by line.
struct Parser {
    agent: ChatAgent,
    /// Antigravity: the step the last text belongs to.
    step: i64,
    /// What it has spent, by model ("" if the tool does not say which).
    used: Vec<(String, Counts)>,
    /// Claude Code: what it has written in this message, which explains a change.
    said: String,
    /// Claude Code: where it may change files without asking.
    free: Vec<PathBuf>,
    /// Codex and Antigravity when they may do things.
    talk: Option<Talk>,
}

pub(crate) fn clip(s: &str, max: usize) -> String {
    let line = s.trim().lines().next().unwrap_or("").trim();
    if line.chars().count() <= max {
        line.to_string()
    } else {
        format!("{}…", line.chars().take(max).collect::<String>())
    }
}

pub(crate) fn step(kind: StepKind, detail: &str) -> Ev {
    Ev::Step(ChatStep { kind, detail: clip(detail, 160) })
}

/// The words of a command written as a POSIX shell would take it; none if it is not well formed.
fn words(cmd: &str) -> Option<Vec<String>> {
    let (mut out, mut word, mut quote) = (Vec::new(), None::<String>, None);
    let mut chars = cmd.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (Some('\''), _) => word.get_or_insert_default().push(c),
            (Some(_), '\\') if !chars.peek().is_some_and(|n| "\\\"$`".contains(*n)) => word.get_or_insert_default().push(c),
            (_, '\\') => word.get_or_insert_default().push(chars.next()?),
            (Some(_), _) => word.get_or_insert_default().push(c),
            (None, '"' | '\'') => {
                word.get_or_insert_default();
                quote = Some(c);
            }
            (None, _) if c.is_whitespace() => out.extend(word.take()),
            (None, _) => word.get_or_insert_default().push(c),
        }
    }
    out.extend(word);
    quote.is_none().then_some(out)
}

/// Codex runs everything through PowerShell: only the command it wrote is of interest, whole and
/// as it wrote it.
pub(crate) fn inner_command(cmd: &str) -> String {
    let all = words(cmd).unwrap_or_default();
    match all.iter().position(|w| w.eq_ignore_ascii_case("-command")) {
        Some(i) if i + 1 < all.len() => all[i + 1..].join(" "),
        _ => cmd.trim().into(),
    }
}

impl Parser {
    fn new(agent: ChatAgent) -> Self {
        Parser { agent, step: -1, used: Vec::new(), said: String::new(), free: Vec::new(), talk: None }
    }

    /// The one for a question, and what to tell the tool to begin, if it is a conversation.
    fn of(a: &Ask) -> (Self, Option<Value>) {
        let mut p = Parser::new(a.agent);
        if a.mode == ChatMode::Edits {
            p.free = a.place.extra.clone();
        }
        if !a.mode.acts() || a.agent == ChatAgent::Claude {
            return (p, None);
        }
        let (talk, first) = Talk::new(a);
        p.talk = Some(talk);
        (p, Some(first))
    }

    fn claude_asks(&self, v: &Value) -> Ev {
        match permit::claude(v, &self.said) {
            Ok(p) if p.shown.kind == PermitKind::Change && permit::plain(&[PathBuf::from(&p.shown.place)], &self.free) => Ev::Send(p.yes),
            Ok(p) => Ev::Permit(p),
            Err(no) => Ev::Send(no),
        }
    }

    fn line(&mut self, line: &str) -> Vec<Ev> {
        let Ok(v) = serde_json::from_str::<Value>(line.trim()) else { return Vec::new() };
        if let Some(talk) = &mut self.talk {
            let evs = talk.line(&v);
            for e in &evs {
                if let Ev::Used(c) = e {
                    self.used = vec![(String::new(), *c)];
                }
            }
            return evs;
        }
        self.count(&v);
        match self.agent {
            ChatAgent::Claude if v["type"] == "control_request" => vec![self.claude_asks(&v)],
            ChatAgent::Claude => {
                let evs = claude_line(&v);
                for e in &evs {
                    match e {
                        Ev::Fresh => self.said.clear(),
                        Ev::Text(t) => self.said += t,
                        _ => {}
                    }
                }
                evs
            }
            ChatAgent::Codex => codex_line(&v),
            ChatAgent::Gemini => self.agy_line(&v),
        }
    }

    /// All of them say what they have spent when they end. Claude Code also as it goes: an answer
    /// that is stopped has spent too.
    fn count(&mut self, v: &Value) {
        let n = |v: &Value, k: &str| v[k].as_i64().unwrap_or(0);
        match self.agent {
            ChatAgent::Claude => match (v["type"].as_str(), v["event"]["type"].as_str()) {
                (Some("stream_event"), Some("message_start")) => {
                    let (m, u) = (&v["event"]["message"], &v["event"]["message"]["usage"]);
                    let c = Counts { input: n(u, "input_tokens"), out: 0, cr: n(u, "cache_read_input_tokens"), cw: n(u, "cache_creation_input_tokens"), n: 0 };
                    self.used.push((m["model"].as_str().unwrap_or("").into(), c));
                }
                (Some("stream_event"), Some("message_delta")) => {
                    if let Some(last) = self.used.last_mut() {
                        last.1.out = n(&v["event"]["usage"], "output_tokens");
                    }
                }
                (Some("result"), _) => {
                    let all = v["modelUsage"].as_object().filter(|m| !m.is_empty());
                    if let Some(all) = all {
                        let one =
                            |u| Counts { input: n(u, "inputTokens"), out: n(u, "outputTokens"), cr: n(u, "cacheReadInputTokens"), cw: n(u, "cacheCreationInputTokens"), n: 0 };
                        self.used = all.iter().map(|(m, u)| (m.clone(), one(u))).collect();
                    }
                }
                _ => {}
            },
            ChatAgent::Codex => {
                if v["type"] == "turn.completed" && codex_known(&v["usage"]) {
                    self.used.push((String::new(), codex_counts(&v["usage"])));
                }
            }
            ChatAgent::Gemini => {
                if v["event"] == "result" {
                    self.used.push((String::new(), agy_counts(&v["result"]["usage"])));
                }
            }
        }
    }

    /// What the run has spent with each model. It is one answer, whatever it took: it counts for
    /// the model that did the most.
    fn spent(self) -> Vec<(String, Counts)> {
        let mut out: Vec<(String, Counts)> = Vec::new();
        for (model, c) in self.used.into_iter().filter(|u| u.1.total() > 0) {
            match out.iter_mut().find(|o| o.0 == model) {
                Some(o) => o.1.plus(&c),
                None => out.push((model, c)),
            }
        }
        if let Some(most) = out.iter_mut().max_by_key(|o| o.1.total()) {
            most.1.n = 1;
        }
        out
    }

    fn agy_line(&mut self, v: &Value) -> Vec<Ev> {
        let mut out = Vec::new();
        match v["event"].as_str() {
            Some("step_update") => {
                let u = &v["step_update"];
                match u["step_type"].as_str() {
                    Some("agent_response") => {
                        let n = u["step_index"].as_i64().unwrap_or(0);
                        if let Some(t) = u["text_delta"].as_str().filter(|t| !t.is_empty()) {
                            if n != self.step {
                                self.step = n;
                                out.push(Ev::Fresh);
                            }
                            out.push(Ev::Text(t.into()));
                        }
                    }
                    Some("tool") if u["state"] == "ACTIVE" => {
                        let name = u["tool_name"].as_str().unwrap_or("");
                        let p = &u["tool_info"]["parameters"];
                        let arg = |keys: &[&str]| keys.iter().find_map(|k| p[*k].as_str()).unwrap_or("").to_string();
                        out.push(match name {
                            "read_file" | "view_file" | "list_dir" => step(StepKind::Read, &arg(&["Path", "AbsolutePath", "DirectoryPath"])),
                            "grep_search" | "find_by_name" => step(StepKind::Search, &arg(&["Query", "Pattern"])),
                            "search_web" | "read_url_content" | "read_url" => step(StepKind::Web, &arg(&["query", "Query", "Url"])),
                            _ => step(StepKind::Other, name),
                        });
                    }
                    _ => {}
                }
            }
            Some("result") => {
                let r = &v["result"];
                let text = r["response"].as_str().unwrap_or("").trim().to_string();
                out.push(if r["status"] == "SUCCESS" {
                    Ev::Done(text)
                } else {
                    let why = r["error"].as_str().or_else(|| str_at(r, &["error", "message"])).map(str::to_string);
                    Ev::Fail(why.or((!text.is_empty()).then_some(text)).unwrap_or_else(|| r["status"].as_str().unwrap_or("").into()))
                });
            }
            Some("error") => out.extend(v["error"].as_str().or_else(|| str_at(v, &["error", "message"])).map(|e| Ev::Warn(e.into()))),
            _ => {}
        }
        out
    }
}

/// Antigravity's own counts. What it thinks and what it reads from the cache may go apart or
/// inside what comes out and what goes in: its total tells.
pub(crate) fn agy_counts(u: &Value) -> Counts {
    let n = |k: &str| u[k].as_i64().unwrap_or(0);
    let (input, out, thinking, cr) = (n("input_tokens"), n("output_tokens"), n("thinking_tokens"), n("cache_read_tokens"));
    let apart = n("total_tokens") - input - out;
    let (thinking, inside) = match apart {
        _ if apart == thinking + cr => (thinking, 0),
        _ if apart == thinking => (thinking, cr),
        _ if apart == cr => (0, 0),
        0 => (0, cr),
        _ => (thinking, 0),
    };
    Counts { input: (input - inside).max(0), out: out + thinking, cr, cw: 0, n: 0 }
}

fn claude_line(v: &Value) -> Vec<Ev> {
    let mut out = Vec::new();
    // What a sub-agent says is not part of the answer.
    if v["parent_tool_use_id"].is_string() {
        return out;
    }
    match v["type"].as_str() {
        Some("stream_event") => {
            let e = &v["event"];
            match e["type"].as_str() {
                Some("message_start") => out.push(Ev::Fresh),
                Some("content_block_delta") if e["delta"]["type"] == "text_delta" => out.extend(e["delta"]["text"].as_str().map(|t| Ev::Text(t.into()))),
                _ => {}
            }
        }
        Some("assistant") => {
            for b in v["message"]["content"].as_array().into_iter().flatten().filter(|b| b["type"] == "tool_use") {
                let i = |k: &str| b["input"][k].as_str().unwrap_or("");
                out.push(match b["name"].as_str().unwrap_or("") {
                    "Read" => step(StepKind::Read, i("file_path")),
                    "Grep" | "Glob" => step(StepKind::Search, i("pattern")),
                    "WebSearch" => step(StepKind::Web, i("query")),
                    "Edit" | "Write" => step(StepKind::Change, i("file_path")),
                    // What it is for is said better than done.
                    "Bash" | "PowerShell" => step(StepKind::Run, if i("description").is_empty() { i("command") } else { i("description") }),
                    other => step(StepKind::Other, other),
                });
            }
        }
        Some("result") => {
            let text = v["result"].as_str().unwrap_or("").trim().to_string();
            out.push(if v["is_error"] == true {
                let errors = v["errors"].as_array().into_iter().flatten().filter_map(|e| e.as_str()).collect::<Vec<_>>().join("\n");
                Ev::Fail(if text.is_empty() { errors } else { text })
            } else {
                Ev::Done(text)
            });
        }
        _ => {}
    }
    out
}

fn codex_line(v: &Value) -> Vec<Ev> {
    let item = &v["item"];
    let mut out = Vec::new();
    match (v["type"].as_str(), item["type"].as_str()) {
        (Some("item.started"), Some("command_execution")) => out.push(step(StepKind::Run, &inner_command(item["command"].as_str().unwrap_or("")))),
        (Some("item.started" | "item.completed"), Some("web_search")) => out.push(step(StepKind::Web, item["query"].as_str().unwrap_or(""))),
        (Some("item.completed"), Some("agent_message")) => {
            let text = item["text"].as_str().unwrap_or("");
            if item["phase"] == "commentary" {
                out.push(step(StepKind::Note, text));
            } else {
                out.extend([Ev::Fresh, Ev::Text(text.into())]);
            }
        }
        (Some("turn.completed"), _) => out.push(Ev::Done(String::new())),
        (Some("turn.failed"), _) => out.push(Ev::Fail(str_at(v, &["error", "message"]).unwrap_or("").into())),
        // Also sent while it reconnects.
        (Some("error"), _) => out.extend(v["message"].as_str().map(|m| Ev::Warn(m.into()))),
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(extra: &[&str]) -> Place {
        Place { dir: r"C:\p".into(), extra: extra.iter().map(PathBuf::from).collect(), vars: Vec::new() }
    }

    /// The answer and the last step a run leaves, as `ask` puts them together.
    fn play(agent: ChatAgent, lines: &[&str]) -> (String, Option<ChatStep>, Option<String>) {
        let mut p = Parser::new(agent);
        let (mut text, mut last, mut fail) = (String::new(), None, None);
        for ev in lines.iter().flat_map(|l| p.line(l)) {
            match ev {
                Ev::Fresh => text.clear(),
                Ev::Text(t) => text += &t,
                Ev::Step(s) => last = Some(s),
                Ev::Done(t) if !t.is_empty() => text = t,
                Ev::Done(_) | Ev::Warn(_) | Ev::Used(_) => {}
                Ev::Send(_) | Ev::Permit(_) => panic!("nobody to answer"),
                Ev::Fail(e) => fail = Some(e),
            }
        }
        (text, last, fail)
    }

    #[test]
    fn claude_output() {
        let (text, last, fail) = play(
            ChatAgent::Claude,
            &[
                r#"{"type":"system","subtype":"init","session_id":"0aed-1"}"#,
                r#"{"type":"stream_event","event":{"type":"message_start"},"parent_tool_use_id":null}"#,
                r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Let me look."}},"parent_tool_use_id":null}"#,
                r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Read","input":{"file_path":"C:\\p\\a.ts"}}]},"parent_tool_use_id":null}"#,
                r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"sub"}},"parent_tool_use_id":"toolu_1"}"#,
                r#"{"type":"stream_event","event":{"type":"message_start"},"parent_tool_use_id":null}"#,
                r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"It is "}},"parent_tool_use_id":null}"#,
                r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"a.ts"}},"parent_tool_use_id":null}"#,
                "not json",
                r#"{"type":"result","subtype":"success","is_error":false,"result":"It is a.ts"}"#,
            ],
        );
        assert_eq!((text.as_str(), fail), ("It is a.ts", None));
        assert_eq!(last, Some(ChatStep { kind: StepKind::Read, detail: r"C:\p\a.ts".into() }));
        let failed = play(ChatAgent::Claude, &[r#"{"type":"result","is_error":true,"result":"Not logged in"}"#]);
        assert_eq!(failed.2.as_deref(), Some("Not logged in"));
    }

    #[test]
    fn codex_output() {
        let (text, last, fail) = play(
            ChatAgent::Codex,
            &[
                r#"{"type":"thread.started","thread_id":"01a2-b"}"#,
                r#"{"type":"item.completed","item":{"type":"agent_message","text":"I will look.","phase":"commentary"}}"#,
                r#"{"type":"error","message":"Reconnecting... 1/5"}"#,
                r#"{"type":"item.started","item":{"type":"command_execution","command":"\"C:\\\\W\\\\powershell.exe\" -Command 'git ls-files'"}}"#,
                r#"{"type":"item.completed","item":{"type":"agent_message","text":"Done: a.ts","phase":"final_answer"}}"#,
                r#"{"type":"turn.completed","usage":{}}"#,
            ],
        );
        assert_eq!((text.as_str(), fail), ("Done: a.ts", None));
        assert_eq!(last, Some(ChatStep { kind: StepKind::Run, detail: "git ls-files".into() }));
        assert_eq!(play(ChatAgent::Codex, &[r#"{"type":"turn.failed","error":{"message":"limit"}}"#]).2.as_deref(), Some("limit"));
    }

    #[test]
    fn antigravity_output() {
        let (text, last, fail) = play(
            ChatAgent::Gemini,
            &[
                r#"{"event":"init","conversation_id":"40df-2","init":{}}"#,
                r#"{"event":"step_update","step_update":{"step_index":1,"state":"ACTIVE","step_type":"agent_response","text_delta":"Looking"}}"#,
                r#"{"event":"step_update","step_update":{"step_index":2,"state":"ACTIVE","step_type":"tool","tool_name":"read_file","tool_info":{"parameters":{"Path":"C:\\p\\a.ts"}}}}"#,
                r#"{"event":"step_update","step_update":{"step_index":3,"state":"ACTIVE","step_type":"agent_response","text_delta":"It is "}}"#,
                r#"{"event":"step_update","step_update":{"step_index":3,"state":"DONE","step_type":"agent_response","text_delta":"a.ts\n"}}"#,
                r#"{"event":"result","result":{"status":"SUCCESS","response":""}}"#,
            ],
        );
        assert_eq!((text.as_str(), fail), ("It is a.ts\n", None));
        assert_eq!(last, Some(ChatStep { kind: StepKind::Read, detail: r"C:\p\a.ts".into() }));
        assert_eq!(play(ChatAgent::Gemini, &[r#"{"event":"result","result":{"status":"ERROR","response":""}}"#]).2.as_deref(), Some("ERROR"));
    }

    /// What each tool says it has spent, in the shapes they gave on 2026-12-22.
    #[test]
    fn what_an_answer_has_spent() {
        let spent = |agent, lines: &[&str]| {
            let mut p = Parser::new(agent);
            lines.iter().for_each(|l| drop(p.line(l)));
            p.spent()
        };
        let c = |input, out, cr, cw, n| Counts { input, out, cr, cw, n };
        let going = [
            r#"{"type":"stream_event","event":{"type":"message_start","message":{"model":"claude-a","usage":{"input_tokens":2,"cache_creation_input_tokens":4308,"cache_read_input_tokens":0,"output_tokens":1}}}}"#,
            r#"{"type":"stream_event","event":{"type":"message_delta","usage":{"output_tokens":94}}}"#,
            r#"{"type":"stream_event","event":{"type":"message_start","message":{"model":"claude-a","usage":{"input_tokens":2,"cache_creation_input_tokens":227,"cache_read_input_tokens":4308}}}}"#,
        ];
        // Stopped halfway: what it had said until then.
        assert_eq!(spent(ChatAgent::Claude, &going), [("claude-a".into(), c(4, 94, 4308, 4535, 1))]);
        // At the end, its own totals take the place of the sum. It is one answer, of the main model.
        let end = r#"{"type":"result","is_error":false,"result":"x","modelUsage":{"claude-a":{"inputTokens":4,"outputTokens":98,"cacheReadInputTokens":4308,"cacheCreationInputTokens":4535},"claude-b":{"inputTokens":9,"outputTokens":1}}}"#;
        let all = spent(ChatAgent::Claude, &[&going[..], &[end]].concat());
        assert_eq!(all, [("claude-a".into(), c(4, 98, 4308, 4535, 1)), ("claude-b".into(), c(9, 1, 0, 0, 0))]);
        let codex = r#"{"type":"turn.completed","usage":{"input_tokens":13691,"cached_input_tokens":11520,"cache_write_input_tokens":0,"output_tokens":6}}"#;
        assert_eq!(spent(ChatAgent::Codex, &[codex]), [(String::new(), c(2171, 6, 11520, 0, 1))]);
        assert!(spent(ChatAgent::Codex, &[r#"{"type":"turn.completed","usage":{}}"#]).is_empty());
        let none =
            r#"{"event":"result","result":{"status":"ERROR","error":"x","usage":{"input_tokens":0,"output_tokens":0,"thinking_tokens":0,"cache_read_tokens":0,"total_tokens":0}}}"#;
        assert!(spent(ChatAgent::Gemini, &[none]).is_empty());
        let agy = |total| agy_counts(&json!({ "input_tokens": 100, "output_tokens": 20, "thinking_tokens": 7, "cache_read_tokens": 60, "total_tokens": total }));
        assert_eq!([agy(187), agy(127), agy(180), agy(120)], [c(100, 27, 60, 0, 0), c(40, 27, 60, 0, 0), c(100, 20, 60, 0, 0), c(40, 20, 60, 0, 0)]);
    }

    #[test]
    fn the_model_codex_uses_on_its_own() {
        let dir = std::env::temp_dir().join(format!("vertice-codex-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(codex_default(&dir), None);
        std::fs::write(dir.join("models_cache.json"), r#"{"models":[{"slug":"gpt-h","visibility":"hide"},{"slug":"gpt-l","visibility":"list"}]}"#).unwrap();
        std::fs::write(dir.join("config.toml"), "model_reasoning_effort = \"high\"\n[profiles.x]\nmodel = \"no\"\n").unwrap();
        assert_eq!(codex_default(&dir).as_deref(), Some("gpt-l"));
        std::fs::write(dir.join("config.toml"), "model = \"gpt-s\" # mine\n[tui]\n").unwrap();
        assert_eq!(codex_default(&dir).as_deref(), Some("gpt-s"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The point of the chat: whatever the question, none of the tools can write.
    #[test]
    fn every_tool_is_run_read_only() {
        let p = place(&[r"D:\lib"]);
        let after = |args: &[String], flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned().unwrap_or_default();
        for tools in [true, false] {
            for agent in ChatAgent::ALL {
                let (args, input) = command_line(&Ask {
                    agent,
                    place: &p,
                    model: "m-1",
                    system: "Be brief",
                    input: "--yolo \"notes\"\nand more",
                    images: &[r"C:\i\a.png".into()],
                    tools,
                    mode: ChatMode::Read,
                });
                assert_eq!(after(&args, "--model"), "m-1");
                // The question never becomes an option of the program.
                assert!(!args.iter().any(|a| a.contains("yolo")) && input.contains("--yolo"));
                match agent {
                    ChatAgent::Claude => {
                        for flag in ["--restricted", "--strict-mcp-config", "--no-session-persistence"] {
                            assert!(args.contains(&flag.to_string()), "{flag}");
                        }
                        assert!(!args.iter().any(|a| a.starts_with("--permission")));
                        let given = after(&args, "--tools");
                        assert!(if tools { given.split(',').all(|t| ["Read", "Grep", "Glob", "WebSearch"].contains(&t)) } else { given.is_empty() });
                        assert_eq!(after(&args, "--allowedTools"), "WebSearch");
                        assert_eq!(args.contains(&r"D:\lib".to_string()), tools);
                    }
                    ChatAgent::Codex => {
                        assert_eq!(after(&args, "--sandbox"), "read-only");
                        assert!(args.contains(&"approval_policy=never".to_string()) && args.contains(&"--ephemeral".to_string()));
                        assert_eq!(args.last().map(String::as_str), Some("-"));
                        assert_eq!(after(&args, "--image"), r"C:\i\a.png");
                    }
                    ChatAgent::Gemini => {
                        let deny = serde_json::from_str::<Value>(&after(&args, "--settings")).unwrap()["permissions"]["deny"].clone();
                        for rule in ["write_file(*)", "command(*)", "mcp(*)"] {
                            assert!(deny.as_array().unwrap().contains(&json!(rule)), "{rule}");
                        }
                        assert_eq!(input.matches('\n').count(), 1);
                        assert!(!args.contains(&"--effort".to_string()), "it conflicts with the model");
                    }
                }
            }
        }
    }

    /// When it may do things, it asks us, and the user's settings do not answer for them.
    #[test]
    fn claude_asks_before_it_does_something() {
        let p = place(&[r"D:\lib"]);
        let run = |mode| command_line(&Ask { agent: ChatAgent::Claude, place: &p, model: "", system: "Be brief", input: "--yolo\nclean it", images: &[], tools: true, mode });
        for (mode, name) in [(ChatMode::Ask, None), (ChatMode::Edits, None), (ChatMode::Auto, Some("auto"))] {
            let (args, input) = run(mode);
            let after = |flag: &str| args.iter().position(|a| a == flag).map(|i| args[i + 1].as_str());
            assert!(args.contains(&"--restricted".to_string()) && !args.iter().any(|a| a.contains("skip-permissions") || a.contains("yolo")));
            assert_eq!((after("--permission-prompt-tool"), after("--permission-mode"), after("--allowedTools")), (Some("stdio"), name, Some("WebSearch")));
            assert!(after("--tools").unwrap().contains("PowerShell"));
            assert_eq!(serde_json::from_str::<Value>(&input).unwrap()["message"]["content"], "--yolo\nclean it");
            assert_eq!(input.matches('\n').count(), 1);
        }
        let mut talk = Parser::new(ChatAgent::Claude);
        talk.line(r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"The button goes green."}},"parent_tool_use_id":null}"#);
        let ask = r#"{"type":"control_request","request_id":"r","request":{"subtype":"can_use_tool","tool_name":"Edit","input":{"file_path":"a.css","old_string":"red","new_string":"green"}}}"#;
        assert!(matches!(&talk.line(ask)[..], [Ev::Permit(p)] if p.shown.why == "The button goes green." && p.shown.what == "- red\n+ green"));
        assert!(matches!(&talk.line(r#"{"type":"control_request","request_id":"r","request":{"subtype":"other"}}"#)[..], [Ev::Send(_)]));
        // Accepting edits: the ordinary files of the projects, and nothing else.
        let (mut talk, _) = Parser::of(&Ask { agent: ChatAgent::Claude, place: &p, model: "", system: "", input: "", images: &[], tools: true, mode: ChatMode::Edits });
        for (tool, file, free) in [("Edit", r"D:\\lib\\a.css", true), ("Write", r"D:\\lib\\.env", false), ("Edit", r"D:\\other\\a.css", false), ("Bash", r"D:\\lib\\a.css", false)]
        {
            let ask = format!(r#"{{"type":"control_request","request_id":"r","request":{{"subtype":"can_use_tool","tool_name":"{tool}","input":{{"file_path":"{file}"}}}}}}"#);
            assert_eq!(matches!(&talk.line(&ask)[..], [Ev::Send(v)] if v["response"]["response"]["behavior"] == "allow"), free, "{tool} {file}");
        }
    }

    #[test]
    fn the_command_codex_wrote_is_shown_whole() {
        let cmd = r#""C:\\W\\powershell.exe" -Command '$d = '"'a b'; Get-Item "'$d | Out-File "x y"'"#;
        assert_eq!(inner_command(cmd), r#"$d = 'a b'; Get-Item $d | Out-File "x y""#);
        assert_eq!(inner_command("git status"), "git status");
        assert_eq!(inner_command(r#"bash -lc 'it is"#), r#"bash -lc 'it is"#);
        assert_eq!(words(r#"a "" 'b c'\ d "e\f""#).unwrap(), ["a", "", "b c d", r"e\f"]);
    }

    #[test]
    fn models_versions_and_ids() {
        assert!(version_key("openai.chatgpt-26.1215.6-win32-x64") > version_key("openai.chatgpt-26.930.9-win32-x64"));
        assert_eq!(parse_agy_models("Fetching available models...\ngemini-4-low\tGemini (Low)\n"), vec![ChatModel { id: "gemini-4-low".into(), name: "Gemini (Low)".into() }]);
        let v = json!({ "models": [{ "slug": "gpt-6", "display_name": "GPT-6", "visibility": "list" }, { "slug": "x", "visibility": "hide" }] });
        assert_eq!(codex_models(&v), vec![ChatModel { id: "gpt-6".into(), name: "GPT-6".into() }]);
        assert!(valid_model("claude-opus-5-5[1m]") && !valid_model("--yolo") && !valid_model("a b"));
    }
}
