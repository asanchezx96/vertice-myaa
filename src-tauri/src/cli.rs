//! The agents already installed on this computer (Claude Code, Codex, Antigravity), run once per
//! question through their own command line. The app has no login or API of its own here.
//!
//! They only read. Each tool is held to it by its own means, not by asking the model:
//!  - Claude Code: `--restricted` and only the tools that read and search (`--tools`);
//!  - Codex: its read-only sandbox, with nothing to approve;
//!  - Antigravity: deny rules for this run (its plan mode does not stop a write).
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::engine::lock;
use crate::folders::in_path;
use crate::i18n::tr;
use crate::paths;
use crate::util::{read_json, str_at, Result};

/// A tool that has answered gets this long to close by itself.
const EXIT_WAIT: Duration = Duration::from_secs(5);

/// How much the agents think before answering: little, to answer soon.
const EFFORT: &str = "low";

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

    /// The tool's program: the command line if there is one, otherwise the one its VS Code
    /// extension carries.
    fn exe(self) -> Option<PathBuf> {
        match self {
            ChatAgent::Claude => in_path(&["claude.exe", "claude.cmd"]).or_else(|| in_extension("anthropic.claude-code-", r"resources\native-binary\claude.exe")),
            ChatAgent::Codex => in_path(&["codex.exe", "codex.cmd"]).or_else(|| in_extension("openai.chatgpt-", r"bin\windows-x86_64\codex.exe")),
            ChatAgent::Gemini => in_path(&["agy.exe"]).or_else(|| paths::get().claude_dir.parent().map(|h| h.join(r".gemini\bin\agy.exe")).filter(|p| p.is_file())),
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
    /// It may read in the folders of `place` and search the web; if not, it can only answer.
    pub tools: bool,
}

/// How a question is going.
pub enum Live<'a> {
    /// The process, to be able to stop it.
    Started(u32),
    /// The answer so far.
    Text(&'a str),
    Step(ChatStep),
}

/// The arguments and what goes in through stdin.
fn command_line(a: &Ask) -> (Vec<String>, String) {
    let mut args: Vec<String> = Vec::new();
    let mut add = |xs: &[&str]| args.extend(xs.iter().map(|x| x.to_string()));
    let folders: Vec<String> = if a.tools { a.place.extra.iter().map(|p| p.display().to_string()).collect() } else { Vec::new() };
    let mut input = a.input.to_string();
    match a.agent {
        ChatAgent::Claude => {
            add(&["-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages", "--restricted", "--strict-mcp-config", "--no-session-persistence"]);
            add(&["--tools", if a.tools { "Read,Grep,Glob,WebSearch" } else { "" }, "--allowedTools", "WebSearch", "--effort", EFFORT, "--system-prompt", a.system]);
            for d in &folders {
                add(&["--add-dir", d]);
            }
        }
        ChatAgent::Codex => {
            // Its sandbox reads anywhere: it needs no list of folders. Values that are not TOML
            // are taken as plain text: no quotes to get wrong.
            add(&["exec", "--json", "--ephemeral", "--sandbox", "read-only", "--skip-git-repo-check", "-c", "approval_policy=never"]);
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
    if let Some(mut stdin) = child.stdin.take() {
        // Its own thread: a tool that writes before reading everything must not block us.
        std::thread::spawn(move || {
            let _ = stdin.write_all(input.as_bytes());
        });
    }
    let mut parser = Parser::new(a.agent);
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
    wait(&mut child);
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
enum Ev {
    /// Another message starts: the text before it was a comment on the way.
    Fresh,
    Text(String),
    Step(ChatStep),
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
}

fn clip(s: &str, max: usize) -> String {
    let line = s.trim().lines().next().unwrap_or("").trim();
    if line.chars().count() <= max {
        line.to_string()
    } else {
        format!("{}…", line.chars().take(max).collect::<String>())
    }
}

fn step(kind: StepKind, detail: &str) -> Ev {
    Ev::Step(ChatStep { kind, detail: clip(detail, 160) })
}

/// Codex runs everything through PowerShell: only the command it wrote is of interest.
fn inner_command(cmd: &str) -> &str {
    let c = cmd.split_once(" -Command ").map_or(cmd, |(_, c)| c).trim();
    [('"', '"'), ('\'', '\'')].iter().find_map(|&(a, b)| c.strip_prefix(a)?.strip_suffix(b)).unwrap_or(c)
}

impl Parser {
    fn new(agent: ChatAgent) -> Self {
        Parser { agent, step: -1 }
    }

    fn line(&mut self, line: &str) -> Vec<Ev> {
        let Ok(v) = serde_json::from_str::<Value>(line.trim()) else { return Vec::new() };
        match self.agent {
            ChatAgent::Claude => claude_line(&v),
            ChatAgent::Codex => codex_line(&v),
            ChatAgent::Gemini => self.agy_line(&v),
        }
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
        (Some("item.started"), Some("command_execution")) => out.push(step(StepKind::Run, inner_command(item["command"].as_str().unwrap_or("")))),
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
                Ev::Done(_) | Ev::Warn(_) => {}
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

    /// The point of the chat: whatever the question, none of the tools can write.
    #[test]
    fn every_tool_is_run_read_only() {
        let p = place(&[r"D:\lib"]);
        let after = |args: &[String], flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned().unwrap_or_default();
        for tools in [true, false] {
            for agent in ChatAgent::ALL {
                let (args, input) = command_line(&Ask { agent, place: &p, model: "m-1", system: "Be brief", input: "--yolo \"notes\"\nand more", tools });
                assert_eq!(after(&args, "--model"), "m-1");
                // The question never becomes an option of the program.
                assert!(!args.iter().any(|a| a.contains("yolo")) && input.contains("--yolo"));
                match agent {
                    ChatAgent::Claude => {
                        for flag in ["--restricted", "--strict-mcp-config", "--no-session-persistence"] {
                            assert!(args.contains(&flag.to_string()), "{flag}");
                        }
                        let given = after(&args, "--tools");
                        assert!(if tools { given.split(',').all(|t| ["Read", "Grep", "Glob", "WebSearch"].contains(&t)) } else { given.is_empty() });
                        assert_eq!(after(&args, "--allowedTools"), "WebSearch");
                        assert_eq!(args.contains(&r"D:\lib".to_string()), tools);
                    }
                    ChatAgent::Codex => {
                        assert_eq!(after(&args, "--sandbox"), "read-only");
                        assert!(args.contains(&"approval_policy=never".to_string()) && args.contains(&"--ephemeral".to_string()));
                        assert_eq!(args.last().map(String::as_str), Some("-"));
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

    #[test]
    fn models_versions_and_ids() {
        assert!(version_key("openai.chatgpt-26.1215.6-win32-x64") > version_key("openai.chatgpt-26.930.9-win32-x64"));
        assert_eq!(parse_agy_models("Fetching available models...\ngemini-4-low\tGemini (Low)\n"), vec![ChatModel { id: "gemini-4-low".into(), name: "Gemini (Low)".into() }]);
        let v = json!({ "models": [{ "slug": "gpt-6", "display_name": "GPT-6", "visibility": "list" }, { "slug": "x", "visibility": "hide" }] });
        assert_eq!(codex_models(&v), vec![ChatModel { id: "gpt-6".into(), name: "GPT-6".into() }]);
        assert!(valid_model("claude-opus-5-5[1m]") && !valid_model("--yolo") && !valid_model("a b"));
    }
}
