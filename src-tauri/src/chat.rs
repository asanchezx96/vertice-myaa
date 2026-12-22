//! The chat window: questions to the agents already installed (Claude Code, Codex, Antigravity),
//! asked from a project's folder with its account.
//!
//! Every question runs the tool's own command line once and reads what it prints as it goes;
//! the next question resumes the same conversation. The app has no login or API of its own here.
//!
//! The chat only reads. Each tool is held to it by its own means, not by asking the model:
//!  - Claude Code: `--restricted` and only the tools that read and search (`--tools`);
//!  - Codex: its read-only sandbox, with nothing to approve;
//!  - Antigravity: deny rules for this run (its plan mode does not stop a write).
//!
//! There is one conversation per project, agent and account, kept in chats.json.
use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};
use tauri_specta::Event;

use crate::engine::{lock, Core};
use crate::folders::{in_path, RunPlace};
use crate::i18n::tr;
use crate::paths;
use crate::util::{now_ms, read_json, str_at, write_atomic, Result};

/// Kept per conversation / conversations kept (the oldest go first).
const MAX_MESSAGES: usize = 100;
const MAX_CHATS: usize = 60;
const MAX_QUESTION: usize = 100_000;
/// The page is told about new text at most this often.
const EMIT_EVERY: Duration = Duration::from_millis(80);
/// A tool that has answered gets this long to close by itself.
const EXIT_WAIT: Duration = Duration::from_secs(5);

/// Deny rules win over the user's own settings; they last for this run only.
const AGY_READ_ONLY: &str = r#"{"permissions":{"deny":["write_file(*)","command(*)","mcp(*)","execute_url(*)","download_url(*)"]}}"#;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum ChatAgent {
    Claude,
    Codex,
    Gemini,
}

/// Which conversation: the page always sends all of it.
#[derive(Deserialize, Clone, Debug, specta::Type)]
pub struct ChatTarget {
    pub agent: ChatAgent,
    /// Path of an added project; "" = no project.
    pub project: String,
    /// Account id, only looked at without a project (a project has its own account).
    pub account: String,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum ChatRole {
    User,
    Agent,
    Error,
}

#[derive(Serialize, Deserialize, Clone, Debug, specta::Type)]
pub struct ChatMessage {
    pub role: ChatRole,
    pub text: String,
    pub at: i64,
    /// The user stopped this answer.
    #[serde(default)]
    pub stopped: bool,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum StepKind {
    Read,
    Search,
    Run,
    Web,
    Note,
    Other,
}

/// What the agent is doing right now.
#[derive(Serialize, Clone, PartialEq, Debug, specta::Type)]
pub struct ChatStep {
    pub kind: StepKind,
    pub detail: String,
}

#[derive(Serialize, Clone, Debug, specta::Type)]
pub struct ChatView {
    pub key: String,
    pub messages: Vec<ChatMessage>,
    pub busy: bool,
    /// The answer so far, while busy.
    pub partial: String,
    pub step: Option<ChatStep>,
}

/// The `chat` event: how the answer of a conversation is going. With `busy` false it ended and
/// the page reads the conversation again.
#[derive(Serialize, Clone, specta::Type, tauri_specta::Event)]
#[tauri_specta(event_name = "chat")]
pub struct ChatEvent {
    pub key: String,
    pub busy: bool,
    pub partial: String,
    pub step: Option<ChatStep>,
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

    fn id(self) -> &'static str {
        match self {
            ChatAgent::Claude => "claude",
            ChatAgent::Codex => "codex",
            ChatAgent::Gemini => "gemini",
        }
    }

    fn name(self) -> &'static str {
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
fn hidden(cmd: &mut Command) -> &mut Command {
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

fn valid_model(m: &str) -> bool {
    !m.is_empty() && m.len() <= 80 && !m.starts_with('-') && m.chars().all(|c| c.is_ascii_alphanumeric() || "._:-[]/".contains(c))
}

fn valid_session(s: &str) -> bool {
    !s.is_empty() && s.len() <= 80 && !s.starts_with('-') && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

// ---------------- what each tool is run with ----------------

/// What the agent is told about where it is answering. One line without quotes: it travels as
/// an argument, and a .cmd cannot take more.
fn intro(place: &RunPlace, project: bool) -> String {
    let mut s = String::from(
        "You are answering in a small chat window on the desktop. Keep answers short and direct, in the language of the question, in Markdown. \
         This chat is read-only: do not try to change files or settings. ",
    );
    if project {
        s += "Look at the files of the project in the current folder when the question is about it, and name files by their path inside the project. \
              If a change is needed, say what you would change; the user can continue this conversation in a terminal with the >_ button of the chat.";
        if !place.extra.is_empty() {
            s += &format!(" The project also has these folders: {}.", place.extra.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("; "));
        }
    } else {
        s += "No project is chosen: answer from what you know, and search the web if you can and it helps.";
    }
    s
}

struct Ask<'a> {
    agent: ChatAgent,
    place: &'a RunPlace,
    project: bool,
    model: &'a str,
    /// Conversation to resume, "" for a new one.
    session: &'a str,
    question: &'a str,
}

/// The arguments and what goes in through stdin.
fn command_line(a: &Ask) -> (Vec<String>, String) {
    let intro = intro(a.place, a.project);
    let mut args: Vec<String> = Vec::new();
    let mut add = |xs: &[&str]| args.extend(xs.iter().map(|x| x.to_string()));
    let extra: Vec<String> = a.place.extra.iter().map(|p| p.display().to_string()).collect();
    match a.agent {
        ChatAgent::Claude => {
            add(&["-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages", "--restricted", "--strict-mcp-config"]);
            add(&["--tools", if a.project { "Read,Grep,Glob,WebSearch" } else { "WebSearch" }, "--allowedTools", "WebSearch"]);
            add(&["--append-system-prompt", &intro]);
            if !a.model.is_empty() {
                add(&["--model", a.model]);
            }
            if !a.session.is_empty() {
                add(&["--resume", a.session]);
            }
            for d in &extra {
                add(&["--add-dir", d]);
            }
            (args, a.question.to_string())
        }
        ChatAgent::Codex => {
            // Values that are not TOML are taken as plain text: no quotes to get wrong.
            add(&["exec", "--json", "--sandbox", "read-only", "--skip-git-repo-check", "-c", "approval_policy=never"]);
            add(&["-c", &format!("developer_instructions={intro}")]);
            if !a.model.is_empty() {
                add(&["--model", a.model]);
            }
            if !a.session.is_empty() {
                add(&["resume", a.session]);
            }
            add(&["-"]);
            (args, a.question.to_string())
        }
        ChatAgent::Gemini => {
            // Its own server: stopping an answer must not take down the shared one.
            add(&["--no-server", "--settings", AGY_READ_ONLY, "--input-format", "stream-json", "--output-format", "stream-json"]);
            if !a.model.is_empty() {
                add(&["--model", a.model]);
            }
            if !a.session.is_empty() {
                add(&["--conversation", a.session]);
            }
            for d in &extra {
                add(&["--add-dir", d]);
            }
            // It has no option for instructions: they go before the first question.
            let text = if a.session.is_empty() { format!("{intro}\n\n---\n\n{}", a.question) } else { a.question.to_string() };
            (args, format!("{}\n", json!({ "event": "user", "message": { "content": text } })))
        }
    }
}

/// The tool itself, on the same conversation, for a terminal.
fn resume_line(agent: ChatAgent, exe: &Path, session: &str) -> Vec<String> {
    let mut v = vec![exe.display().to_string()];
    // The Codex inside the VS Code extension is not a whole installation: without this its
    // terminal interface refuses to start.
    if agent == ChatAgent::Codex && exe.components().any(|c| c.as_os_str() == "extensions") {
        v.push("--no-daemon".into());
    }
    if valid_session(session) {
        v.push(
            match agent {
                ChatAgent::Claude => "--resume",
                ChatAgent::Codex => "resume",
                ChatAgent::Gemini => "--conversation",
            }
            .into(),
        );
        v.push(session.into());
    }
    v
}

// ---------------- what each tool prints ----------------

#[derive(PartialEq, Debug)]
enum Ev {
    Session(String),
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
            Some("init") => out.extend(v["conversation_id"].as_str().map(|s| Ev::Session(s.into()))),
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
        Some("system") if v["subtype"] == "init" => out.extend(v["session_id"].as_str().map(|s| Ev::Session(s.into()))),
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
        (Some("thread.started"), _) => out.extend(v["thread_id"].as_str().map(|s| Ev::Session(s.into()))),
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

// ---------------- conversations ----------------

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
struct Chat {
    /// The tool's own id of the conversation, to resume it.
    session: String,
    messages: Vec<ChatMessage>,
}

impl Chat {
    fn push(&mut self, role: ChatRole, text: String, stopped: bool) {
        self.messages.push(ChatMessage { role, text, at: now_ms(), stopped });
        let over = self.messages.len().saturating_sub(MAX_MESSAGES);
        self.messages.drain(..over);
    }
    fn last_at(&self) -> i64 {
        self.messages.last().map_or(0, |m| m.at)
    }
}

/// An answer on its way.
#[derive(Default)]
struct Run {
    pid: u32,
    partial: String,
    step: Option<ChatStep>,
    stopped: bool,
}

#[derive(Default)]
struct Inner {
    chats: BTreeMap<String, Chat>,
    runs: HashMap<String, Run>,
}

pub struct Chats {
    file: PathBuf,
    /// Where the questions without a project run: an empty folder.
    general: PathBuf,
    inner: Mutex<Inner>,
}

/// Everything a conversation needs, worked out from what the page sent.
struct Spot {
    key: String,
    place: RunPlace,
    project: bool,
}

impl Chats {
    pub fn load(data_dir: &Path) -> Self {
        let file = data_dir.join("chats.json");
        let chats = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Chats { file, general: data_dir.join("general-chat"), inner: Mutex::new(Inner { chats, runs: HashMap::new() }) }
    }

    fn save(&self, inner: &mut Inner) {
        while inner.chats.len() > MAX_CHATS {
            let Some(old) = inner.chats.iter().filter(|(k, _)| !inner.runs.contains_key(*k)).min_by_key(|(_, c)| c.last_at()).map(|(k, _)| k.clone()) else { break };
            inner.chats.remove(&old);
        }
        let done = serde_json::to_vec(&inner.chats).map_err(|e| e.to_string()).and_then(|b| write_atomic(&self.file, &b).map_err(|e| e.to_string()));
        if let Err(e) = done {
            crate::util::log(format!("Could not save the chats: {e}"));
        }
    }

    fn spot(&self, app: &AppHandle, t: &ChatTarget) -> Result<Spot> {
        let core = app.state::<Arc<Core>>();
        let folders = lock(&core.folders);
        let place = if t.project.is_empty() {
            std::fs::create_dir_all(&self.general)?;
            // Antigravity has one login per Windows user.
            let id = if t.agent == ChatAgent::Gemini { "" } else { t.account.as_str() };
            let (account, vars) = folders.account_env(id)?;
            RunPlace { dir: self.general.clone(), extra: Vec::new(), name: "Chat".into(), account_id: id.into(), account, vars }
        } else {
            if !folders.has_entry(&t.project) {
                crate::bail!("{}", tr("That project is no longer in the list", "Ese proyecto ya no está en la lista"));
            }
            folders.run_place(&t.project)?
        };
        let account = if t.agent == ChatAgent::Gemini { "" } else { &place.account_id };
        let key = format!("{}|{}|{account}", t.project.to_lowercase(), t.agent.id());
        Ok(Spot { key, project: !t.project.is_empty(), place })
    }

    fn view(inner: &Inner, spot: &Spot) -> ChatView {
        let run = inner.runs.get(&spot.key);
        ChatView {
            key: spot.key.clone(),
            messages: inner.chats.get(&spot.key).map(|c| c.messages.clone()).unwrap_or_default(),
            busy: run.is_some(),
            partial: run.map(|r| r.partial.clone()).unwrap_or_default(),
            step: run.and_then(|r| r.step.clone()),
        }
    }

    pub fn get(&self, app: &AppHandle, t: &ChatTarget) -> Result<ChatView> {
        let spot = self.spot(app, t)?;
        Ok(Self::view(&lock(&self.inner), &spot))
    }

    /// Asks `text`; the answer arrives with the `chat` event.
    pub fn send(&self, app: &AppHandle, t: &ChatTarget, model: &str, text: &str) -> Result<ChatView> {
        let text = text.trim();
        if text.is_empty() {
            crate::bail!("{}", tr("Write a question", "Escribe una pregunta"));
        }
        if text.len() > MAX_QUESTION {
            crate::bail!("{}", tr("The question is too long", "La pregunta es demasiado larga"));
        }
        if !model.is_empty() && !valid_model(model) {
            crate::bail!("{}", tr("Unknown model", "Modelo desconocido"));
        }
        let spot = self.spot(app, t)?;
        let exe = t.agent.need_exe()?;
        let mut inner = lock(&self.inner);
        if inner.runs.contains_key(&spot.key) {
            crate::bail!("{}", tr("Still answering the last question", "Aún responde la pregunta anterior"));
        }
        let chat = inner.chats.entry(spot.key.clone()).or_default();
        let session = Some(chat.session.clone()).filter(|s| valid_session(s)).unwrap_or_default();
        let (args, input) = command_line(&Ask { agent: t.agent, place: &spot.place, project: spot.project, model, session: &session, question: text });
        let mut cmd = Command::new(&exe);
        cmd.args(args).current_dir(&spot.place.dir).env_remove("CLAUDE_CONFIG_DIR").env_remove("CODEX_HOME").envs(spot.place.vars.iter().map(|(k, v)| (*k, v)));
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let child = hidden(&mut cmd).spawn().map_err(|e| format!("{}: {e}", tr("Could not start the agent", "No se pudo iniciar el agente")))?;
        chat.push(ChatRole::User, text.to_string(), false);
        inner.runs.insert(spot.key.clone(), Run { pid: child.id(), ..Default::default() });
        self.save(&mut inner);
        let view = Self::view(&inner, &spot);
        drop(inner);
        let (app, agent) = (app.clone(), t.agent);
        std::thread::spawn(move || answer(&app, agent, &spot.key, child, input));
        Ok(view)
    }

    /// Stops the answer on its way, keeping what was written.
    pub fn stop(&self, app: &AppHandle, t: &ChatTarget) -> Result<()> {
        let spot = self.spot(app, t)?;
        // The lock is held until the kill: the process cannot end and leave its id to another.
        let mut inner = lock(&self.inner);
        if let Some(run) = inner.runs.get_mut(&spot.key) {
            run.stopped = true;
            kill_tree(run.pid);
        }
        Ok(())
    }

    /// Starts over: the next question opens a new conversation. The old one stays in the
    /// tool's own history.
    pub fn clear(&self, app: &AppHandle, t: &ChatTarget) -> Result<ChatView> {
        let spot = self.spot(app, t)?;
        let mut inner = lock(&self.inner);
        if inner.runs.contains_key(&spot.key) {
            crate::bail!("{}", tr("Stop the answer first", "Detén antes la respuesta"));
        }
        if inner.chats.remove(&spot.key).is_some() {
            self.save(&mut inner);
        }
        Ok(Self::view(&inner, &spot))
    }

    /// Continues the conversation in a terminal, where the tool has its usual permissions.
    pub fn terminal(&self, app: &AppHandle, t: &ChatTarget) -> Result<()> {
        let spot = self.spot(app, t)?;
        let exe = t.agent.need_exe()?;
        let session = lock(&self.inner).chats.get(&spot.key).map(|c| c.session.clone()).unwrap_or_default();
        crate::folders::open_terminal_at(&spot.place, &resume_line(t.agent, &exe, &session))
    }
}

/// Ends a process and the ones it started (Codex runs commands through PowerShell).
fn kill_tree(pid: u32) {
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

/// Follows one run of the tool until it ends, telling the page as it goes.
fn answer(app: &AppHandle, agent: ChatAgent, key: &str, mut child: Child, input: String) {
    let chats = app.state::<Chats>();
    let stderr = collect_stderr(&mut child);
    if let Some(mut stdin) = child.stdin.take() {
        // Its own thread: a tool that writes before reading everything must not block us.
        std::thread::spawn(move || {
            let _ = stdin.write_all(input.as_bytes());
        });
    }
    let mut parser = Parser::new(agent);
    let mut fail: Option<String> = None;
    let mut warn = String::new();
    let mut ended = false;
    let mut last = Instant::now();
    if let Some(stdout) = child.stdout.take() {
        let mut r = BufReader::new(stdout);
        let mut buf = Vec::new();
        while !ended {
            buf.clear();
            if !r.read_until(b'\n', &mut buf).is_ok_and(|n| n > 0) {
                break;
            }
            let events = parser.line(&String::from_utf8_lossy(&buf));
            if events.is_empty() {
                continue;
            }
            let mut inner = lock(&chats.inner);
            let mut now = false;
            for ev in events {
                if let Ev::Session(s) = ev {
                    if let Some(c) = inner.chats.get_mut(key).filter(|_| valid_session(&s)) {
                        c.session = s;
                    }
                    continue;
                }
                let Some(run) = inner.runs.get_mut(key) else { continue };
                match ev {
                    Ev::Fresh => run.partial.clear(),
                    Ev::Text(t) => run.partial.push_str(&t),
                    Ev::Step(s) => {
                        now = true;
                        run.step = Some(s);
                    }
                    Ev::Done(t) => {
                        ended = true;
                        if !t.is_empty() {
                            run.partial = t;
                        }
                    }
                    Ev::Fail(e) => {
                        ended = true;
                        fail = Some(e);
                    }
                    Ev::Warn(e) => warn = e,
                    Ev::Session(_) => {}
                }
            }
            if !ended && (now || last.elapsed() >= EMIT_EVERY) {
                last = Instant::now();
                if let Some(run) = inner.runs.get(key) {
                    let e = ChatEvent { key: key.into(), busy: true, partial: run.partial.clone(), step: run.step.clone() };
                    drop(inner);
                    let _ = e.emit(app);
                }
            }
        }
        // Keep the pipe open while the tool closes, or it could fail on its last lines.
        std::thread::spawn(move || std::io::copy(&mut r.take(u64::MAX), &mut std::io::sink()));
    }
    let until = Instant::now() + EXIT_WAIT;
    while matches!(child.try_wait(), Ok(None)) {
        if Instant::now() >= until {
            kill_tree(child.id());
            let _ = child.wait();
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }

    let mut inner = lock(&chats.inner);
    let run = inner.runs.remove(key).unwrap_or_default();
    let text = run.partial.trim().to_string();
    let chat = inner.chats.entry(key.to_string()).or_default();
    if run.stopped {
        chat.push(ChatRole::Agent, text, true);
    } else if let Some(e) = fail.or_else(|| text.is_empty().then(String::new)) {
        let err = lock(&stderr).trim().to_string();
        let why = [e, warn, err].into_iter().find(|s| !s.trim().is_empty());
        let why = why.unwrap_or_else(|| tr("The agent ended without an answer.", "El agente terminó sin responder.").into());
        crate::util::log(format!("Chat with {}: {}", agent.name(), clip(&why, 300)));
        chat.push(ChatRole::Error, why, false);
    } else {
        chat.push(ChatRole::Agent, text, false);
    }
    chats.save(&mut inner);
    drop(inner);
    let _ = ChatEvent { key: key.into(), busy: false, partial: String::new(), step: None }.emit(app);
}

// ---------------- links ----------------

/// Opens a web address of an answer in the browser. Nothing else: an answer can be made to
/// say anything by the files it read.
pub fn open_link(url: &str) -> Result<()> {
    static WEB: OnceLock<regex_lite::Regex> = OnceLock::new();
    let web = WEB.get_or_init(|| regex_lite::Regex::new(r#"^https?://[^\s"'<>\\^`{|}]+$"#).expect("valid regex"));
    if url.len() > 2000 || !web.is_match(url) {
        crate::bail!("{}", tr("That is not a web address", "Eso no es una dirección web"));
    }
    hidden(Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", url])).spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(extra: &[&str]) -> RunPlace {
        RunPlace { dir: r"C:\p".into(), extra: extra.iter().map(PathBuf::from).collect(), name: "p".into(), account_id: "".into(), account: "Normal".into(), vars: Vec::new() }
    }

    /// The answer and the last step a run leaves, as `answer` puts them together.
    fn play(agent: ChatAgent, lines: &[&str]) -> (String, String, Option<ChatStep>, Option<String>) {
        let mut p = Parser::new(agent);
        let (mut session, mut text, mut last, mut fail) = (String::new(), String::new(), None, None);
        for ev in lines.iter().flat_map(|l| p.line(l)) {
            match ev {
                Ev::Session(s) => session = s,
                Ev::Fresh => text.clear(),
                Ev::Text(t) => text += &t,
                Ev::Step(s) => last = Some(s),
                Ev::Done(t) if !t.is_empty() => text = t,
                Ev::Done(_) | Ev::Warn(_) => {}
                Ev::Fail(e) => fail = Some(e),
            }
        }
        (session, text, last, fail)
    }

    #[test]
    fn claude_output() {
        let (session, text, last, fail) = play(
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
        assert_eq!((session.as_str(), text.as_str(), fail), ("0aed-1", "It is a.ts", None));
        assert_eq!(last, Some(ChatStep { kind: StepKind::Read, detail: r"C:\p\a.ts".into() }));
        let failed = play(ChatAgent::Claude, &[r#"{"type":"result","is_error":true,"result":"Not logged in"}"#]);
        assert_eq!(failed.3.as_deref(), Some("Not logged in"));
    }

    #[test]
    fn codex_output() {
        let (session, text, last, fail) = play(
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
        assert_eq!((session.as_str(), text.as_str(), fail), ("01a2-b", "Done: a.ts", None));
        assert_eq!(last, Some(ChatStep { kind: StepKind::Run, detail: "git ls-files".into() }));
        assert_eq!(play(ChatAgent::Codex, &[r#"{"type":"turn.failed","error":{"message":"limit"}}"#]).3.as_deref(), Some("limit"));
    }

    #[test]
    fn antigravity_output() {
        let (session, text, last, fail) = play(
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
        assert_eq!((session.as_str(), text.as_str(), fail), ("40df-2", "It is a.ts\n", None));
        assert_eq!(last, Some(ChatStep { kind: StepKind::Read, detail: r"C:\p\a.ts".into() }));
        assert_eq!(play(ChatAgent::Gemini, &[r#"{"event":"result","result":{"status":"ERROR","response":""}}"#]).3.as_deref(), Some("ERROR"));
    }

    /// The point of the chat: whatever the question, none of the tools can write.
    #[test]
    fn every_tool_is_run_read_only() {
        for session in ["", "01a2-b"] {
            for project in [true, false] {
                let p = place(&[r"D:\lib"]);
                let line = |agent| command_line(&Ask { agent, place: &p, project, model: "m-1", session, question: "--dangerously-skip-permissions" });
                let after = |args: &[String], flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned().unwrap_or_default();

                let (args, input) = line(ChatAgent::Claude);
                assert!(args.contains(&"--restricted".to_string()) && args.contains(&"--strict-mcp-config".to_string()));
                assert!(after(&args, "--tools").split(',').all(|t| ["Read", "Grep", "Glob", "WebSearch"].contains(&t)));
                assert_eq!(after(&args, "--allowedTools"), "WebSearch");
                // The question never becomes an option of the program.
                assert_eq!(input, "--dangerously-skip-permissions");
                assert!(!args.iter().any(|a| a.contains("dangerously")));

                let (args, input) = line(ChatAgent::Codex);
                assert_eq!(after(&args, "--sandbox"), "read-only");
                assert!(args.contains(&"approval_policy=never".to_string()));
                assert_eq!((args.last().map(String::as_str), input.as_str()), (Some("-"), "--dangerously-skip-permissions"));

                let (args, input) = line(ChatAgent::Gemini);
                let deny = serde_json::from_str::<Value>(&after(&args, "--settings")).unwrap()["permissions"]["deny"].clone();
                for rule in ["write_file(*)", "command(*)", "mcp(*)"] {
                    assert!(deny.as_array().unwrap().contains(&json!(rule)), "{rule}");
                }
                assert!(serde_json::from_str::<Value>(input.trim()).unwrap()["message"]["content"].as_str().unwrap().ends_with("--dangerously-skip-permissions"));
                assert_eq!(input.matches('\n').count(), 1);
            }
        }
    }

    #[test]
    fn arguments_fit_a_cmd_file() {
        for agent in ChatAgent::ALL.into_iter().filter(|a| *a != ChatAgent::Gemini) {
            let p = place(&[r"D:\lib"]);
            let (args, _) = command_line(&Ask { agent, place: &p, project: true, model: "", session: "", question: "q" });
            assert!(args.iter().all(|a| !a.contains(['"', '\n', '\r'])), "{args:?}");
        }
    }

    #[test]
    fn models_versions_and_ids() {
        assert!(version_key("openai.chatgpt-26.1215.6-win32-x64") > version_key("openai.chatgpt-26.930.9-win32-x64"));
        assert_eq!(parse_agy_models("Fetching available models...\ngemini-4-low\tGemini (Low)\n"), vec![ChatModel { id: "gemini-4-low".into(), name: "Gemini (Low)".into() }]);
        let v = json!({ "models": [{ "slug": "gpt-6", "display_name": "GPT-6", "visibility": "list" }, { "slug": "x", "visibility": "hide" }] });
        assert_eq!(codex_models(&v), vec![ChatModel { id: "gpt-6".into(), name: "GPT-6".into() }]);
        assert!(valid_model("claude-opus-5-5[1m]") && !valid_model("--yolo") && !valid_model("a b"));
        assert!(valid_session("0aed7991-6262") && !valid_session("-x") && !valid_session("a;b") && !valid_session(""));
        assert_eq!(resume_line(ChatAgent::Codex, Path::new("codex.exe"), "01a2"), ["codex.exe", "resume", "01a2"]);
        assert_eq!(resume_line(ChatAgent::Claude, Path::new("claude.exe"), ""), ["claude.exe"]);
        let carried = r"C:\Users\a\.vscode\extensions\openai.chatgpt-1\bin\codex.exe";
        assert_eq!(resume_line(ChatAgent::Codex, Path::new(carried), "01a2"), [carried, "--no-daemon", "resume", "01a2"]);
    }

    #[test]
    fn only_web_links_open() {
        for bad in ["file:///C:/Windows/System32/calc.exe", "calc.exe", "https://a.b/\" & calc", "javascript:alert(1)", "https://", "ms-settings:"] {
            assert!(open_link(bad).is_err(), "{bad}");
        }
    }
}
