//! Live view of what Claude Code, Codex and Antigravity are doing: who asked whom, what each
//! one answered, and every step in between. It is read from the transcripts the tools already
//! write (the same files usage.rs counts tokens from); nothing is sent anywhere or saved.
//!
//! It only works while the Agents view is open: the page calls `agents_poll` a few times a
//! second, each call reads what was appended since the last one, and the whole watcher is
//! dropped a minute after the last call.
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, UNIX_EPOCH};

use base64::Engine;
use regex_lite::Regex;
use serde::Serialize;
use serde_json::Value;

use crate::i18n::{es, tr};
use crate::paths;
use crate::usage::{project_key, read_new_lines};
use crate::util::{iso_to_ms, now_ms, AppError, Result};

const MAX_EVENTS: usize = 3000;
/// The last events of every session stay, however old.
const KEEP_PER_SESSION: usize = 12;
const TEXT_MAX: usize = 3000;
const OUT_MAX: usize = 1500;
const IDLE_DROP: Duration = Duration::from_secs(60);
/// A task shows up in the other tool within this long of the command that launched it.
const LINK_WINDOW_MS: i64 = 30_000;
const IMAGE_MAX: u64 = 16 * 1024 * 1024;

// ---------------- what the page gets (see ui/src/bindings.ts) ----------------

#[derive(Serialize, specta::Type, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum AgentTool {
    Claude,
    Codex,
    /// Antigravity (the same key the rest of the app uses for it).
    Gemini,
}

impl AgentTool {
    fn id(self) -> &'static str {
        match self {
            AgentTool::Claude => "claude",
            AgentTool::Codex => "codex",
            AgentTool::Gemini => "gemini",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            AgentTool::Claude => "Claude Code",
            AgentTool::Codex => "Codex",
            AgentTool::Gemini => "Antigravity",
        }
    }
    /// How much of a conversation already under way is read when it is first seen. Codex
    /// keeps generated images inside its transcript, so its files are much larger.
    fn backfill(self) -> u64 {
        match self {
            AgentTool::Claude => 64 << 20,
            AgentTool::Codex => 64 << 20,
            AgentTool::Gemini => 16 << 20,
        }
    }
}

#[derive(Serialize, specta::Type, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum AgentKind {
    /// What the agent was asked (by you, or by the agent that launched it).
    User,
    Say,
    Think,
    Tool,
    Result,
    Image,
    /// Claude Code launching another agent.
    Handoff,
    Status,
}

#[derive(Serialize, specta::Type, Clone, Debug)]
pub struct AgentSaid {
    pub text: String,
    pub ts: i64,
}

/// An image a transcript mentions; its bytes are fetched with `agents_image`.
#[derive(Serialize, specta::Type, Clone, Debug)]
pub struct AgentImage {
    pub id: String,
    pub name: String,
}

#[derive(Serialize, specta::Type, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AgentEvent {
    pub id: String,
    /// Order of arrival, to break ties between events of the same instant.
    pub seq: i64,
    /// Changes every time the event does: the page asks for what is newer than its cursor.
    pub rev: i64,
    pub ts: i64,
    pub agent: AgentTool,
    /// Key of its session.
    pub sid: String,
    pub kind: AgentKind,
    pub label: String,
    pub text: String,
    /// Output of a command or tool, once it finished.
    pub out: String,
    pub err: bool,
    pub meta: String,
    /// For a handoff: the tool that received the task.
    pub to: Option<AgentTool>,
    pub images: Vec<AgentImage>,
}

#[derive(Serialize, specta::Type, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AgentSession {
    pub key: String,
    pub agent: AgentTool,
    /// 1, 2, 3… per tool, in the order they were first seen.
    pub n: u32,
    pub rev: i64,
    /// Antigravity's IDE (as opposed to its command line).
    pub ide: bool,
    pub title: String,
    pub cwd: String,
    pub model: String,
    pub tokens: i64,
    pub last: i64,
    pub done: bool,
    /// Sub-agent (Antigravity's, or one Claude Code launched with its Agent tool): the session that created it.
    pub parent: String,
    /// The Claude Code session that launched it.
    pub from: String,
    /// `from` was deduced from the folder and the time, not seen in a command.
    pub weak: bool,
    pub ask: Option<AgentSaid>,
    pub reply: Option<AgentSaid>,
    /// Folder of the project it belongs to (as usage.rs writes project folders).
    pub project: String,
}

#[derive(Serialize, specta::Type, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct AgentsDelta {
    /// Identifies the watcher: when it changes, everything the page had is stale.
    pub epoch: i64,
    pub cursor: i64,
    pub reset: bool,
    pub sessions: Vec<AgentSession>,
    /// Oldest first.
    pub events: Vec<AgentEvent>,
}

// ---------------- small helpers ----------------

/// At most `max` characters, noting how many were left out.
fn cut(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        None => s.to_string(),
        Some((i, _)) => format!("{}\n… (+{})", &s[..i], s[i..].chars().count()),
    }
}

pub fn one_line(s: &str, max: usize) -> String {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    match t.char_indices().nth(max) {
        None => t,
        Some((i, _)) => format!("{}…", &t[..i]),
    }
}

/// The text between `a` and `b` (to the end if `b` is missing).
pub fn between<'a>(s: &'a str, a: &str, b: &str) -> Option<&'a str> {
    let rest = &s[s.find(a)? + a.len()..];
    Some(rest.find(b).map_or(rest, |j| &rest[..j]).trim())
}

fn str_of<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// Joins `["a", {"text": "b"}]` into "a\nb".
fn text_of(v: &Value) -> String {
    let parts: Vec<&str> = v.as_array().map(|a| a.iter().filter_map(|c| c.as_str().or_else(|| c.get("text").and_then(Value::as_str))).collect()).unwrap_or_default();
    parts.join("\n").trim().to_string()
}

/// `v` as compact JSON with long strings shortened.
fn compact_json(v: &Value, max: usize) -> String {
    fn shrink(v: &Value) -> Value {
        match v {
            Value::String(s) if s.chars().count() > 300 => Value::String(format!("{}…", s.chars().take(120).collect::<String>())),
            Value::Array(a) => Value::Array(a.iter().map(shrink).collect()),
            Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), shrink(x))).collect()),
            other => other.clone(),
        }
    }
    cut(&serde_json::to_string_pretty(&shrink(v)).unwrap_or_default(), max)
}

/// A value Antigravity wrote as a JSON string inside a string: `"\"C:\\x\""` → `C:\x`.
pub fn unquote(v: &Value) -> String {
    let Some(s) = v.as_str() else { return v.to_string() };
    if s.starts_with(['"', '[', '{']) {
        match serde_json::from_str::<Value>(s) {
            Ok(Value::String(inner)) => return inner,
            Ok(other) => return serde_json::to_string_pretty(&other).unwrap_or_else(|_| s.to_string()),
            Err(_) => {}
        }
    }
    s.to_string()
}

/// `file:///C:/a%20b/c.png` → `C:\a b\c.png`; a plain path is returned as it is.
fn uri_path(s: &str) -> String {
    let Some(rest) = s.strip_prefix("file:///") else { return s.to_string() };
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = (bytes[i] == b'%').then(|| rest.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        match hex {
            Some(b) => {
                out.push(b);
                i += 3;
            }
            None => {
                out.push(if bytes[i] == b'/' { b'\\' } else { bytes[i] });
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn norm(p: &str) -> String {
    project_key(p).to_lowercase()
}

/// `p` is `base` or somewhere inside it.
fn within(p: &str, base: &str) -> bool {
    let (p, b) = (norm(p), norm(base));
    !b.is_empty() && (p == b || p.strip_prefix(&b).is_some_and(|rest| rest.starts_with('\\')))
}

fn related(a: &str, b: &str) -> bool {
    within(a, b) || within(b, a)
}

fn is_abs_path(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
}

/// The command of a `CommandExecution` of Codex.
pub fn codex_command(it: &Value) -> String {
    let parsed: Vec<&str> = it["parsed_cmd"].as_array().map(|a| a.iter().filter_map(|c| c["cmd"].as_str()).collect()).unwrap_or_default();
    if parsed.is_empty() {
        it["command"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ")).unwrap_or_default()
    } else {
        parsed.join("\n")
    }
}

/// The folder of the first file, outside the user's own folder, among what Antigravity gives a tool.
pub fn gemini_dir<'a>(mut args: impl Iterator<Item = &'a str>) -> Option<String> {
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let found = args.find(|v| is_abs_path(v) && (home.is_empty() || !within(v, &home)))?;
    Path::new(found).parent().map(|p| p.to_string_lossy().into_owned())
}

fn file_ms(t: std::io::Result<std::time::SystemTime>) -> Option<i64> {
    Some(t.ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis() as i64)
}

/// The first `max` bytes of a file, as text.
fn read_head(file: &Path, max: usize) -> String {
    let mut buf = vec![0u8; max];
    let n = fs::File::open(file).and_then(|mut f| f.read(&mut buf)).unwrap_or(0);
    String::from_utf8_lossy(&buf[..n]).into_owned()
}

/// The first `"key":"…"` string value in a piece of JSON text.
fn json_string_in(text: &str, key: &str) -> Option<String> {
    let marker = format!("\"{key}\":\"");
    let start = text.find(&marker)? + marker.len() - 1;
    let bytes = text.as_bytes();
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'"' => return serde_json::from_str(&text[start..=i]).ok(),
            _ => i += 1,
        }
    }
    None
}

/// Whether the first bytes of a line contain `needle` (to skip huge lines without parsing them).
fn starts_with_type(line: &str, kinds: &[&str]) -> bool {
    let head = &line.as_bytes()[..line.len().min(160)];
    let head = String::from_utf8_lossy(head);
    kinds.iter().any(|k| head.contains(&format!("\"type\":\"{k}\"")))
}

fn codex_launch() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r#"(?i)(^|[\s/\\"'&|;(])codex(\.exe)?["']?\s+(exec|review)\b(\s+(--help|-h)\b)?"#).expect("valid regex"))
}

fn agy_launch() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r#"(?i)(^|[\s/\\"'&|;(])agy(\.exe)?["']?(\s[^|;&\n]*?)?\s(--print|--prompt|--continue|--conversation|--resume|-[pcri])\b"#).expect("valid regex"))
}

fn agy_word() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)\bagy\b|antigravity").expect("valid regex"))
}

fn subagent_id() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r#""conversationId":\s*"([0-9a-f-]{36})""#).expect("valid regex"))
}

/// The tool a shell command launches without a window, if any.
fn launches(cmd: &str) -> Option<AgentTool> {
    if codex_launch().captures(cmd).is_some_and(|c| c.get(4).is_none()) {
        Some(AgentTool::Codex)
    } else if agy_launch().is_match(cmd) {
        Some(AgentTool::Gemini)
    } else {
        None
    }
}

// ---------------- the watcher ----------------

struct Tracked {
    file: PathBuf,
    agent: AgentTool,
    offset: u64,
    /// Reading started in the middle of the file: the first line is half a line.
    skip_first: bool,
}

struct Sess {
    view: AgentSession,
    /// Claude Code: the folder the session was opened in (it may `cd` elsewhere later).
    root: String,
    born: i64,
    /// Codex started with `codex exec` (no window): something else launched it.
    headless: bool,
    count: u32,
    /// Claude Code sub-agent: what its `.meta.json` says.
    sub: Option<ClaudeSub>,
}

/// A Claude Code sub-agent: `<session>/subagents/agent-<id>.jsonl`, beside `agent-<id>.meta.json`.
struct ClaudeSub {
    /// The session whose folder holds it.
    owner: String,
    meta: PathBuf,
    /// The Agent call that launched it, in the owner or in another sub-agent.
    tool_use: String,
    depth: u64,
    done: bool,
}

#[derive(Default)]
struct Draft {
    label: String,
    text: String,
    out: String,
    err: bool,
    meta: String,
    to: Option<AgentTool>,
    images: Vec<AgentImage>,
}

fn draft(label: impl Into<String>, text: impl Into<String>) -> Draft {
    Draft { label: label.into(), text: text.into(), ..Default::default() }
}

pub struct Watcher {
    epoch: i64,
    hours: u32,
    rev: i64,
    seq: i64,
    tracked: HashMap<String, Tracked>,
    sessions: HashMap<String, Sess>,
    events: HashMap<String, AgentEvent>,
    /// Image id → file, only for images a transcript mentioned.
    media: HashMap<String, PathBuf>,
    /// Antigravity sub-agent id → key of the session that created it.
    sub_parent: HashMap<String, String>,
    /// Tasks Codex or Antigravity received, not yet matched with the command that launched them.
    orphans: Vec<(String, i64)>,
    counters: [u32; 3],
    /// Number of events at which the oldest are dropped.
    trim_at: usize,
    last_poll: Instant,
    next_scan: [Instant; 3],
    next_weak: Instant,
}

impl Watcher {
    pub fn new(hours: u32) -> Self {
        let now = Instant::now();
        Watcher {
            epoch: now_ms(),
            hours: hours.clamp(1, 72),
            rev: 0,
            seq: 0,
            tracked: HashMap::new(),
            sessions: HashMap::new(),
            events: HashMap::new(),
            media: HashMap::new(),
            sub_parent: HashMap::new(),
            orphans: Vec::new(),
            counters: [0; 3],
            trim_at: MAX_EVENTS + 200,
            last_poll: now,
            next_scan: [now; 3],
            next_weak: now,
        }
    }

    /// Reads what the tools wrote since the last call and returns what changed after `since`.
    pub fn poll(&mut self, since: i64) -> AgentsDelta {
        self.last_poll = Instant::now();
        self.discover();
        self.tail_all();
        self.link_orphans();
        if Instant::now() >= self.next_weak {
            self.next_weak = Instant::now() + Duration::from_secs(5);
            self.weak_link_all();
            let nested: Vec<String> = self.sessions.iter().filter(|(_, s)| s.sub.as_ref().is_some_and(|x| x.depth > 1)).map(|(k, _)| k.clone()).collect();
            for key in nested {
                self.resolve_claude_parent(&key);
            }
        }
        self.refresh_projects();
        self.delta(since)
    }

    fn delta(&self, since: i64) -> AgentsDelta {
        let mut events: Vec<AgentEvent> = self.events.values().filter(|e| e.rev > since).cloned().collect();
        events.sort_by_key(|e| (e.ts, e.seq));
        AgentsDelta {
            epoch: self.epoch,
            cursor: self.rev,
            reset: false,
            sessions: self.sessions.values().filter(|s| s.count > 0 && s.view.rev > since).map(|s| s.view.clone()).collect(),
            events,
        }
    }

    // ---------- sessions and events ----------

    fn add_session(&mut self, agent: AgentTool, sid: &str, ide: bool, last: i64, born: i64) -> String {
        let key = format!("{}:{sid}", agent.id());
        let parent = if agent == AgentTool::Gemini { self.sub_parent.get(sid).cloned().unwrap_or_default() } else { String::new() };
        let view = AgentSession {
            key: key.clone(),
            agent,
            n: 0,
            rev: 0,
            ide,
            title: String::new(),
            cwd: String::new(),
            model: String::new(),
            tokens: 0,
            last,
            done: false,
            parent,
            from: String::new(),
            weak: false,
            ask: None,
            reply: None,
            project: String::new(),
        };
        self.sessions.insert(key.clone(), Sess { view, root: String::new(), born, headless: false, count: 0, sub: None });
        key
    }

    /// Changes a session and marks it as changed.
    fn touch(&mut self, key: &str, f: impl FnOnce(&mut Sess)) {
        self.rev += 1;
        if let Some(s) = self.sessions.get_mut(key) {
            f(s);
            s.view.rev = self.rev;
        }
    }

    fn set_cwd(&mut self, key: &str, cwd: &str) {
        if !cwd.is_empty() && self.sessions.get(key).is_some_and(|s| s.view.cwd != cwd) {
            self.touch(key, |s| s.view.cwd = cwd.to_string());
        }
    }

    fn set_model(&mut self, key: &str, model: &str) {
        if !model.is_empty() && self.sessions.get(key).is_some_and(|s| s.view.model != model) {
            self.touch(key, |s| s.view.model = model.to_string());
        }
    }

    fn set_title(&mut self, key: &str, title: &str, force: bool) {
        let title = one_line(title, 160);
        if !title.is_empty() && self.sessions.get(key).is_some_and(|s| (force || s.view.title.is_empty()) && s.view.title != title) {
            self.touch(key, |s| s.view.title = title);
        }
    }

    /// Adds an event, or replaces the one with the same id (the same step read again).
    fn emit(&mut self, key: &str, id: &str, ts: Option<i64>, kind: AgentKind, d: Draft) {
        let Some(s) = self.sessions.get_mut(key) else { return };
        let full = format!("{key}:{id}");
        self.rev += 1;
        let (text, out) = (cut(&d.text, TEXT_MAX), cut(&d.out, OUT_MAX));
        if let Some(ev) = self.events.get_mut(&full) {
            let said = (!text.is_empty()).then(|| AgentSaid { text: text.clone(), ts: ev.ts });
            (ev.kind, ev.label, ev.text, ev.out, ev.err, ev.meta, ev.to, ev.images) = (kind, d.label, text, out, d.err, d.meta, d.to, d.images);
            ev.rev = self.rev;
            // A message still being written is the same step, read again with more text.
            let after_ask = |t: i64| s.view.ask.as_ref().is_none_or(|a| a.ts <= t);
            match (kind, said) {
                (AgentKind::User, Some(said)) if after_ask(said.ts) => (s.view.ask, s.view.rev) = (Some(said), self.rev),
                (AgentKind::Say, Some(said)) if after_ask(said.ts) && s.view.reply.as_ref().is_none_or(|r| r.ts <= said.ts) => (s.view.reply, s.view.rev) = (Some(said), self.rev),
                _ => {}
            }
            return;
        }
        let ts = ts.unwrap_or_else(now_ms);
        let agent = s.view.agent;
        if s.view.n == 0 {
            self.counters[agent as usize] += 1;
            s.view.n = self.counters[agent as usize];
        }
        s.count += 1;
        s.view.rev = self.rev;
        if !text.is_empty() {
            match kind {
                AgentKind::User => {
                    s.view.ask = Some(AgentSaid { text: text.clone(), ts });
                    s.view.reply = None;
                    if agent != AgentTool::Claude {
                        self.orphans.push((full.clone(), now_ms()));
                    }
                }
                AgentKind::Say => s.view.reply = Some(AgentSaid { text: text.clone(), ts }),
                _ => {}
            }
        }
        self.seq += 1;
        let ev = AgentEvent {
            id: full.clone(),
            seq: self.seq,
            rev: self.rev,
            ts,
            agent,
            sid: key.to_string(),
            kind,
            label: d.label,
            text,
            out,
            err: d.err,
            meta: d.meta,
            to: d.to,
            images: d.images,
        };
        self.events.insert(full, ev);
        if self.events.len() > self.trim_at {
            self.trim();
        }
    }

    /// Changes an event that is already there; false if it is not.
    fn patch(&mut self, id: &str, f: impl FnOnce(&mut AgentEvent)) -> bool {
        self.rev += 1;
        match self.events.get_mut(id) {
            Some(ev) => {
                f(ev);
                ev.rev = self.rev;
                true
            }
            None => false,
        }
    }

    /// Drops the oldest events beyond the limit, but never the last few of a session: an
    /// old conversation still shows how it ended.
    fn trim(&mut self) {
        let mut order: Vec<(i64, i64, &str, &str)> = self.events.values().map(|e| (e.ts, e.seq, e.sid.as_str(), e.id.as_str())).collect();
        order.sort_unstable();
        let mut seen: HashMap<&str, usize> = HashMap::new();
        let kept: HashSet<&str> = order
            .iter()
            .rev()
            .filter(|(_, _, sid, _)| {
                let n = seen.entry(sid).or_default();
                *n += 1;
                *n <= KEEP_PER_SESSION
            })
            .map(|(.., id)| *id)
            .collect();
        let excess = order.len().saturating_sub(MAX_EVENTS);
        let gone: Vec<String> = order.iter().filter(|(.., id)| !kept.contains(id)).take(excess).map(|(.., id)| id.to_string()).collect();
        for id in &gone {
            self.events.remove(id);
        }
        self.trim_at = self.events.len() + 200;
    }

    fn image(&mut self, path: &str) -> Option<AgentImage> {
        let file = PathBuf::from(uri_path(path));
        let ext = file.extension()?.to_string_lossy().to_lowercase();
        if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif") {
            return None;
        }
        let id: String = sha1_smol::Sha1::from(file.to_string_lossy().to_lowercase().as_bytes()).digest().to_string().chars().take(16).collect();
        let name = file.file_name()?.to_string_lossy().into_owned();
        self.media.insert(id.clone(), file);
        Some(AgentImage { id, name })
    }

    /// A registered image as a `data:` URL.
    pub fn image_data(file: &Path) -> Result<String> {
        if fs::metadata(file)?.len() > IMAGE_MAX {
            return Err(AppError(tr("The image is too large to show", "La imagen es demasiado grande para mostrarla").into()));
        }
        let mime = match file.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
            Some("jpg" | "jpeg") => "image/jpeg",
            Some("webp") => "image/webp",
            Some("gif") => "image/gif",
            _ => "image/png",
        };
        Ok(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(fs::read(file)?)))
    }

    // ---------- finding and reading the transcripts ----------

    fn discover(&mut self) {
        let now = Instant::now();
        if now >= self.next_scan[0] {
            self.next_scan[0] = now + Duration::from_secs(10);
            for (sid, file, sub) in claude_files() {
                let key = format!("claude:{sid}");
                let fresh = !self.tracked.contains_key(&key);
                self.track(AgentTool::Claude, &sid, file, false);
                let Some((owner, meta)) = sub else { continue };
                if let Some(s) = self.sessions.get_mut(&key).filter(|_| fresh) {
                    // Before its lines are read: they all say isSidechain, which a main session skips.
                    s.view.parent = format!("claude:{owner}");
                    s.sub = Some(ClaudeSub { owner, meta, tool_use: String::new(), depth: 1, done: false });
                }
                self.read_claude_meta(&key);
            }
        }
        if now >= self.next_scan[1] {
            self.next_scan[1] = now + Duration::from_secs(2);
            for (sid, file) in codex_files() {
                self.track(AgentTool::Codex, &sid, file, false);
            }
        }
        if now >= self.next_scan[2] {
            self.next_scan[2] = now + Duration::from_secs(4);
            for (sid, file, ide) in gemini_files() {
                self.track(AgentTool::Gemini, &sid, file, ide);
            }
        }
    }

    fn track(&mut self, agent: AgentTool, sid: &str, file: PathBuf, ide: bool) {
        let key = format!("{}:{sid}", agent.id());
        if sid.is_empty() || self.tracked.contains_key(&key) {
            return;
        }
        let Ok(md) = fs::metadata(&file) else { return };
        let Some(last) = file_ms(md.modified()) else { return };
        if now_ms() - last > i64::from(self.hours) * 3_600_000 {
            return;
        }
        let born = file_ms(md.created()).unwrap_or(last);
        self.add_session(agent, sid, ide, last, born);
        match agent {
            AgentTool::Codex => {
                let head = read_head(&file, 16 << 10);
                let headless = head.contains(r#""source":"exec""#) || head.contains(r#""originator":"codex_exec""#);
                let cwd = json_string_in(&head, "cwd").unwrap_or_default();
                if let Some(s) = self.sessions.get_mut(&key) {
                    s.headless = headless;
                    s.view.cwd = cwd;
                }
            }
            AgentTool::Claude => {
                let root = json_string_in(&read_head(&file, 256 << 10), "cwd").unwrap_or_default();
                if let Some(s) = self.sessions.get_mut(&key) {
                    s.root = root;
                }
            }
            AgentTool::Gemini => {}
        }
        let offset = md.len().saturating_sub(agent.backfill());
        self.tracked.insert(key, Tracked { file, agent, offset, skip_first: offset > 0 });
    }

    fn tail_all(&mut self) {
        let keys: Vec<String> = self.tracked.keys().cloned().collect();
        for key in keys {
            let Some(t) = self.tracked.get(&key) else { continue };
            let (file, agent, mut skip) = (t.file.clone(), t.agent, t.skip_first);
            let Ok(md) = fs::metadata(&file) else { continue };
            // A shorter file was written again from the start.
            let offset = if md.len() < t.offset { 0 } else { t.offset };
            if md.len() == offset {
                continue;
            }
            let end = read_new_lines(&file, offset, |line| {
                if std::mem::take(&mut skip) {
                    return;
                }
                self.ingest(agent, &key, line);
            });
            if let Some(t) = self.tracked.get_mut(&key) {
                t.offset = end;
                t.skip_first = skip;
            }
            if let Some(last) = file_ms(md.modified()) {
                self.touch(&key, |s| s.view.last = last);
            }
        }
    }

    fn ingest(&mut self, agent: AgentTool, key: &str, line: &str) {
        if line.len() < 3 {
            return;
        }
        match agent {
            AgentTool::Claude => self.parse_claude(key, line),
            AgentTool::Codex => self.parse_codex(key, line),
            AgentTool::Gemini => self.parse_gemini(key, line),
        }
    }

    // ---------- Codex ----------

    fn parse_codex(&mut self, key: &str, line: &str) {
        // These carry the same content again (and whole images): the events below are enough.
        if starts_with_type(line, &["response_item", "token_usage_record", "world_state"]) {
            return;
        }
        let Ok(o) = serde_json::from_str::<Value>(line) else { return };
        let p = &o["payload"];
        let ts = o["timestamp"].as_str().and_then(iso_to_ms);
        match str_of(&o, "type") {
            "session_meta" => {
                self.set_cwd(key, str_of(p, "cwd"));
                if str_of(p, "source") == "exec" || str_of(p, "originator") == "codex_exec" {
                    self.touch(key, |s| s.headless = true);
                }
            }
            "turn_context" => {
                self.set_cwd(key, str_of(p, "cwd"));
                self.set_model(key, str_of(p, "model"));
            }
            "event_msg" => {
                let oid = format!("o{}", o["ordinal"].as_i64().or(ts).unwrap_or(0));
                match str_of(p, "type") {
                    "task_started" => {
                        self.touch(key, |s| s.view.done = false);
                        self.emit(key, &oid, ts, AgentKind::Status, draft(tr("Turn started", "Turno iniciado"), ""));
                    }
                    "task_complete" => {
                        self.touch(key, |s| s.view.done = true);
                        let secs = p["duration_ms"].as_i64().map(|ms| (ms + 500) / 1000);
                        let text = secs.map(|n| if es() { format!("Duró {n} s") } else { format!("Took {n} s") }).unwrap_or_default();
                        self.emit(key, &oid, ts, AgentKind::Status, draft(tr("Turn finished", "Turno terminado"), text));
                    }
                    "token_count" => {
                        if let Some(n) = p["info"]["total_token_usage"]["total_tokens"].as_i64().filter(|n| *n > 0) {
                            self.touch(key, |s| s.view.tokens = n);
                        }
                    }
                    "item_started" | "item_updated" | "item_completed" => self.codex_item(key, &p["item"], ts, &oid),
                    other => {
                        let low = other.to_lowercase();
                        if ["error", "abort", "denied", "reject", "warning"].iter().any(|w| low.contains(w)) {
                            let text = p["message"].as_str().or_else(|| p["reason"].as_str()).map(str::to_string).unwrap_or_else(|| compact_json(p, 400));
                            self.emit(key, &oid, ts, AgentKind::Status, Draft { err: true, ..draft(other, text) });
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn codex_item(&mut self, key: &str, it: &Value, ts: Option<i64>, oid: &str) {
        let id = it["id"].as_str().map(|i| format!("i{i}")).unwrap_or_else(|| oid.to_string());
        match str_of(it, "type") {
            "UserMessage" => {
                let text = text_of(&it["content"]);
                self.set_title(key, &text, false);
                self.emit(key, &id, ts, AgentKind::User, draft(tr("Task received", "Encargo recibido"), text));
            }
            "AgentMessage" => {
                let label = if str_of(it, "phase") == "commentary" { tr("Comment", "Comentario") } else { tr("Answer", "Respuesta") };
                self.emit(key, &id, ts, AgentKind::Say, draft(label, text_of(&it["content"])));
            }
            "CommandExecution" => {
                let cmd = codex_command(it);
                let code = it["exit_code"].as_i64();
                let meta = code.map(|c| if es() { format!("salida {c}") } else { format!("exit {c}") }).unwrap_or_default();
                let d = Draft { out: str_of(it, "aggregated_output").to_string(), err: code.is_some_and(|c| c != 0), meta, ..draft(tr("Command", "Comando"), cmd) };
                self.emit(key, &id, ts, AgentKind::Tool, d);
            }
            "ImageView" => {
                let img = self.image(str_of(it, "path"));
                let text = img.as_ref().map_or_else(|| str_of(it, "path").to_string(), |i| i.name.clone());
                let d = Draft { images: img.into_iter().collect(), ..draft(tr("Looked at an image", "Miró una imagen"), text) };
                self.emit(key, &id, ts, AgentKind::Image, d);
            }
            "Reasoning" => {
                let text = [text_of(&it["summary_text"]), text_of(&it["raw_content"])].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
                if !text.is_empty() {
                    self.emit(key, &id, ts, AgentKind::Think, draft(tr("Reasoning", "Razonamiento"), text));
                }
            }
            "Extension" if str_of(it, "kind").starts_with("image_gen") => {
                let failed = !it["failure"].is_null();
                let img = self.image(str_of(it, "savedPath"));
                let mut text = str_of(it, "revisedPrompt").to_string();
                if failed {
                    text = format!("{text}\n\n{}", compact_json(&it["failure"], 400)).trim().to_string();
                }
                let label = if failed { tr("Could not generate the image", "No pudo generar la imagen") } else { tr("Generated an image", "Generó una imagen") };
                self.emit(key, &id, ts, AgentKind::Image, Draft { images: img.into_iter().collect(), err: failed, ..draft(label, text) });
            }
            other => {
                let mut rest = it.clone();
                if let Some(o) = rest.as_object_mut() {
                    o.remove("result");
                }
                let label = it["kind"].as_str().unwrap_or(other);
                self.emit(key, &id, ts, AgentKind::Tool, draft(label, compact_json(&rest, 600)));
            }
        }
    }

    // ---------- Antigravity ----------

    fn parse_gemini(&mut self, key: &str, line: &str) {
        let Ok(o) = serde_json::from_str::<Value>(line) else { return };
        let ts = o["created_at"].as_str().and_then(iso_to_ms);
        let base = format!("s{}", o["step_index"].as_i64().unwrap_or(-1));
        let content = str_of(&o, "content");
        match str_of(&o, "type") {
            "USER_INPUT" => {
                let text = between(content, "<USER_REQUEST>", "</USER_REQUEST>").unwrap_or(content).to_string();
                self.set_title(key, &text, false);
                self.emit(key, &base, ts, AgentKind::User, draft(tr("Task received", "Encargo recibido"), text));
            }
            "PLANNER_RESPONSE" => {
                self.set_model(key, str_of(&o, "model"));
                let thinking = str_of(&o, "thinking").trim();
                if !thinking.is_empty() {
                    self.emit(key, &format!("{base}:k"), ts, AgentKind::Think, draft(tr("Reasoning", "Razonamiento"), thinking));
                }
                if !content.trim().is_empty() {
                    self.emit(key, &format!("{base}:m"), ts, AgentKind::Say, draft(tr("Message", "Mensaje"), content.trim()));
                }
                for (i, call) in o["tool_calls"].as_array().into_iter().flatten().enumerate() {
                    let args: Vec<(String, String)> = call["args"].as_object().map(|a| a.iter().map(|(k, v)| (k.clone(), unquote(v))).collect()).unwrap_or_default();
                    // Antigravity does not write its working folder: the first project file it touches tells.
                    if self.sessions.get(key).is_some_and(|s| s.view.cwd.is_empty()) {
                        if let Some(dir) = gemini_dir(args.iter().map(|(_, v)| v.as_str())) {
                            self.set_cwd(key, &dir);
                        }
                    }
                    let text = args.iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join("\n");
                    let label = call["name"].as_str().unwrap_or(tr("Tool", "Herramienta"));
                    self.emit(key, &format!("{base}:t{i}"), ts, AgentKind::Tool, draft(label, text));
                }
            }
            "SYSTEM_MESSAGE" => {
                let inner = between(content, "<SYSTEM_MESSAGE>\n", "</SYSTEM_MESSAGE>").unwrap_or(content);
                // "[Message] timestamp=… sender=… content=…": what another agent sent to this one.
                let peer = inner.starts_with("[Message]").then(|| inner.split_once("content=").map(|(_, c)| c.trim())).flatten();
                let body = peer.unwrap_or(inner);
                let low = body.to_lowercase();
                let err = ["fail", "error", "unavailable", "quota", "exhaust"].iter().any(|w| low.contains(w));
                let label = if peer.is_some() { tr("Message from another agent", "Mensaje de otro agente") } else { tr("System notice", "Aviso del sistema") };
                self.emit(key, &base, ts, AgentKind::Status, Draft { err, ..draft(label, body) });
            }
            _ => {
                let mut text = content;
                while text.starts_with("Created At: ") || text.starts_with("Completed At: ") {
                    text = text.split_once('\n').map_or("", |(_, rest)| rest);
                }
                let uris: Vec<&str> = o["media"].as_array().into_iter().flatten().filter_map(|m| m["uri"].as_str()).collect();
                let images: Vec<AgentImage> = uris.into_iter().filter_map(|u| self.image(u)).collect();
                if text.contains("Created the following subagent") {
                    if let Some(child) = subagent_id().captures(text).and_then(|c| c.get(1)).map(|m| m.as_str().to_string()) {
                        self.sub_parent.insert(child.clone(), key.to_string());
                        let child_key = format!("{}:{child}", AgentTool::Gemini.id());
                        if self.sessions.get(&child_key).is_some_and(|s| s.view.parent.is_empty()) {
                            self.touch(&child_key, |s| s.view.parent = key.to_string());
                        }
                    }
                }
                let pending = !matches!(str_of(&o, "status"), "DONE" | "");
                let (kind, label) = if images.is_empty() { (AgentKind::Result, tr("Result", "Resultado")) } else { (AgentKind::Image, tr("Image", "Imagen")) };
                let text = if !images.is_empty() && text.starts_with("Showing binary file") { "" } else { text };
                let meta = if pending { tr("in progress", "en curso") } else { "" };
                self.emit(key, &base, ts, kind, Draft { images, meta: meta.to_string(), ..draft(label, text) });
            }
        }
    }

    // ---------- Claude Code ----------

    fn parse_claude(&mut self, key: &str, line: &str) {
        // Internal records (requests, queues…), some of them huge: only conversation lines matter.
        const KEEP: [&str; 4] = [r#"{"type":"user""#, r#"{"type":"assistant""#, r#"{"type":"system""#, r#"{"type":"ai-title""#];
        if line.starts_with(r#"{"type":""#) && !KEEP.iter().any(|k| line.starts_with(k)) {
            return;
        }
        let Ok(o) = serde_json::from_str::<Value>(line) else { return };
        let kind = str_of(&o, "type");
        if kind == "ai-title" {
            self.set_title(key, str_of(&o, "aiTitle"), true);
            return;
        }
        // A sub-agent's own transcript is all sidechain; in a main session those lines are not its conversation.
        let sub = self.sessions.get(key).is_some_and(|s| s.sub.is_some());
        if (o["isSidechain"].as_bool() == Some(true) && !sub) || o["isMeta"].as_bool() == Some(true) {
            return;
        }
        self.set_cwd(key, str_of(&o, "cwd"));
        let ts = o["timestamp"].as_str().and_then(iso_to_ms);
        let id = o["uuid"].as_str().map(str::to_string).unwrap_or_else(|| ts.unwrap_or(0).to_string());
        let content = &o["message"]["content"];
        match kind {
            "system" if str_of(&o, "subtype") == "compact_boundary" => {
                self.emit(key, &id, ts, AgentKind::Status, draft(tr("Conversation compacted", "Conversación compactada"), ""));
            }
            // Written by Claude Code when it runs out of room, not by the person.
            "user" if o["isCompactSummary"].as_bool() == Some(true) => {
                let text = content.as_str().map(str::to_string).unwrap_or_else(|| text_of(content));
                self.emit(key, &id, ts, AgentKind::Status, draft(tr("Summary of the conversation so far", "Resumen de la conversación hasta aquí"), text));
            }
            "user" => {
                if let Some(text) = content.as_str() {
                    self.claude_user_text(key, &id, ts, text);
                }
                for (i, b) in content.as_array().into_iter().flatten().enumerate() {
                    match str_of(b, "type") {
                        "text" => self.claude_user_text(key, &format!("{id}:{i}"), ts, str_of(b, "text")),
                        "tool_result" => self.claude_tool_result(key, b, ts),
                        _ => {}
                    }
                }
            }
            "assistant" => {
                self.set_model(key, str_of(&o["message"], "model"));
                for (i, b) in content.as_array().into_iter().flatten().enumerate() {
                    let bid = format!("{id}:{i}");
                    match str_of(b, "type") {
                        "text" if !str_of(b, "text").trim().is_empty() => self.emit(key, &bid, ts, AgentKind::Say, draft(tr("Message", "Mensaje"), str_of(b, "text").trim())),
                        "thinking" if !str_of(b, "thinking").trim().is_empty() => {
                            self.emit(key, &bid, ts, AgentKind::Think, draft(tr("Reasoning", "Razonamiento"), str_of(b, "thinking").trim()));
                        }
                        "tool_use" => self.claude_tool_use(key, b, ts),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn claude_user_text(&mut self, key: &str, id: &str, ts: Option<i64>, raw: &str) {
        let text = raw.trim();
        if text.is_empty() {
            return;
        }
        if text.starts_with("<task-notification>") {
            let what = between(text, "<summary>", "</summary>").or_else(|| between(text, "<status>", "</status>")).unwrap_or("");
            self.emit(key, id, ts, AgentKind::Status, draft(tr("Background task", "Tarea en segundo plano"), what));
        } else if text.starts_with("[Request interrupted") {
            self.emit(key, id, ts, AgentKind::Status, draft(tr("Interrupted by you", "Interrumpido por ti"), ""));
        } else if ["<local-command", "<command-name>", "<command-message>", "<system-reminder>", "<bash-", "<user-prompt-submit-hook"].iter().any(|p| text.starts_with(p)) {
            // What the client adds around the conversation: not part of it.
        } else {
            self.set_title(key, text, false);
            let who = if self.sessions.get(key).is_some_and(|s| s.sub.is_some()) { tr("Task from Claude Code", "Encargo de Claude Code") } else { tr("You", "Tú") };
            self.emit(key, id, ts, AgentKind::User, draft(who, text));
        }
    }

    fn claude_tool_use(&mut self, key: &str, b: &Value, ts: Option<i64>) {
        let name = str_of(b, "name");
        let inp = &b["input"];
        let described = |label: &str| match one_line(str_of(inp, "description"), 90) {
            d if d.is_empty() => label.to_string(),
            d => format!("{label} · {d}"),
        };
        let (mut label, text) = match name {
            "Bash" | "PowerShell" => (described(name), str_of(inp, "command").to_string()),
            "Read" | "Write" | "Edit" | "NotebookEdit" => (name.to_string(), inp["file_path"].as_str().or_else(|| inp["notebook_path"].as_str()).unwrap_or("").to_string()),
            "Grep" | "Glob" => {
                let path = str_of(inp, "path");
                (name.to_string(), if path.is_empty() { str_of(inp, "pattern").to_string() } else { format!("{}  ·  {path}", str_of(inp, "pattern")) })
            }
            "Agent" | "Task" => (described(name), str_of(inp, "prompt").to_string()),
            _ => (name.to_string(), compact_json(inp, 600)),
        };
        let to = matches!(name, "Bash" | "PowerShell").then(|| launches(&text)).flatten();
        if let Some(tool) = to {
            label = task_for(tool, &label);
        }
        let kind = if to.is_some() { AgentKind::Handoff } else { AgentKind::Tool };
        self.emit(key, &format!("tu:{}", str_of(b, "id")), ts, kind, Draft { to, ..draft(label, text) });
    }

    fn claude_tool_result(&mut self, key: &str, b: &Value, ts: Option<i64>) {
        let content = &b["content"];
        let text = match content.as_str() {
            Some(s) => s.to_string(),
            None => content
                .as_array()
                .into_iter()
                .flatten()
                .map(|x| x["text"].as_str().map(str::to_string).unwrap_or_else(|| format!("[{}]", str_of(x, "type"))))
                .collect::<Vec<_>>()
                .join("\n"),
        };
        let err = b["is_error"].as_bool() == Some(true);
        let tool_use = str_of(b, "tool_use_id");
        let out = cut(&text, OUT_MAX);
        if !self.patch(&format!("{key}:tu:{tool_use}"), |ev| (ev.out, ev.err) = (out, err)) {
            self.emit(key, &format!("tr:{tool_use}"), ts, AgentKind::Result, Draft { err, ..draft(tr("Result", "Resultado"), text) });
        }
    }

    /// A sub-agent's `.meta.json`: what it was asked to do, which call launched it and whether it finished.
    fn read_claude_meta(&mut self, key: &str) {
        let Some(sub) = self.sessions.get(key).and_then(|s| s.sub.as_ref()) else { return };
        if sub.done {
            return;
        }
        let Ok(m) = fs::read_to_string(&sub.meta).map_err(|_| ()).and_then(|t| serde_json::from_str::<Value>(&t).map_err(|_| ())) else { return };
        let (tool_use, depth, done) = (str_of(&m, "toolUseId").to_string(), m["spawnDepth"].as_u64().unwrap_or(1), m["finished"].as_bool() == Some(true));
        if let Some(sub) = self.sessions.get_mut(key).and_then(|s| s.sub.as_mut()) {
            (sub.tool_use, sub.depth, sub.done) = (tool_use, depth, done);
        }
        self.set_title(key, str_of(&m, "description"), true);
        if self.sessions.get(key).is_some_and(|s| s.view.model.is_empty()) {
            self.set_model(key, str_of(&m, "model"));
        }
        if self.sessions.get(key).is_some_and(|s| s.view.done != done) {
            self.touch(key, |s| s.view.done = done);
        }
        self.resolve_claude_parent(key);
    }

    /// Who launched a sub-agent: the session whose folder holds it or, for a sub-agent's own
    /// sub-agent, the one with the Agent call it came from.
    fn resolve_claude_parent(&mut self, key: &str) {
        let Some(sub) = self.sessions.get(key).and_then(|s| s.sub.as_ref()) else { return };
        let main = format!("claude:{}", sub.owner);
        let call = format!(":tu:{}", sub.tool_use);
        let mut parent = main.clone();
        if !sub.tool_use.is_empty() && !self.events.contains_key(&format!("{main}{call}")) {
            let found = self.sessions.keys().find(|k| k.as_str() != key && k.starts_with("claude:") && self.events.contains_key(&format!("{k}{call}")));
            if let Some(k) = found {
                parent = k.clone();
            }
        }
        if self.sessions.get(key).is_some_and(|s| s.view.parent != parent) {
            self.touch(key, |s| s.view.parent = parent);
        }
    }

    // ---------- who asked whom ----------

    fn same_project(&self, claude_key: &str, cwd: &str) -> bool {
        self.sessions.get(claude_key).is_some_and(|c| related(&c.view.cwd, cwd) || within(cwd, &c.root))
    }

    /// Claude Code usually launches the others through a script of its own, so the text of the
    /// command is not enough: a task received is matched with the Claude command that started
    /// just before it and names the tool or works in the same project.
    fn try_link(&mut self, user_id: &str) -> bool {
        let Some(u) = self.events.get(user_id) else { return true };
        let (u_ts, tool, sid) = (u.ts, u.agent, u.sid.clone());
        let Some(s) = self.sessions.get(&sid) else { return true };
        if !s.view.parent.is_empty() {
            return true; // a sub-agent: its own tool launched it, not Claude Code
        }
        let cwd = s.view.cwd.clone();
        // Antigravity writes times without milliseconds.
        let slack = if tool == AgentTool::Gemini { 1000 } else { 0 };
        let mut best: Option<(u8, i64, i64, &AgentEvent)> = None;
        for e in self.events.values() {
            let shell = e.kind == AgentKind::Handoff || (e.kind == AgentKind::Tool && (e.label.starts_with("Bash") || e.label.starts_with("PowerShell")));
            if e.agent != AgentTool::Claude || !shell || e.ts < u_ts - LINK_WINDOW_MS || e.ts > u_ts + slack {
                continue;
            }
            let hay = format!("{}\n{}", e.label, e.text);
            let named = if tool == AgentTool::Codex { hay.to_lowercase().contains("codex") } else { agy_word().is_match(&hay) };
            let score = u8::from(named) * 2 + u8::from(self.same_project(&e.sid, &cwd));
            if score > 0 && best.is_none_or(|(bs, bt, bq, _)| (score, e.ts, e.seq) > (bs, bt, bq)) {
                best = Some((score, e.ts, e.seq, e));
            }
        }
        let Some((_, _, _, cmd)) = best else { return false };
        let (cmd_id, cmd_sid, cmd_label, already) = (cmd.id.clone(), cmd.sid.clone(), cmd.label.clone(), cmd.kind == AgentKind::Handoff);
        if !already {
            let label = task_for(tool, &cmd_label);
            self.patch(&cmd_id, |ev| (ev.kind, ev.to, ev.label) = (AgentKind::Handoff, Some(tool), label));
        }
        self.patch(user_id, |ev| ev.label = tr("Task from Claude Code", "Encargo de Claude Code").to_string());
        self.touch(&sid, |s| (s.view.from, s.view.weak) = (cmd_sid, false));
        true
    }

    fn link_orphans(&mut self) {
        let now = now_ms();
        let pending = std::mem::take(&mut self.orphans);
        for (id, at) in pending {
            if !self.try_link(&id) && now - at < 60_000 {
                self.orphans.push((id, at));
            }
        }
    }

    /// With the launching command out of sight (it was left out of what was read), a session
    /// started without a window is assumed to come from the Claude Code session that was
    /// working in the same project at that moment.
    fn weak_link_all(&mut self) {
        let mut found: Vec<(String, String)> = Vec::new();
        for s in self.sessions.values() {
            let v = &s.view;
            let launched = match v.agent {
                AgentTool::Claude => false,
                AgentTool::Codex => s.headless,
                AgentTool::Gemini => !v.ide,
            };
            if !launched || s.count == 0 || !v.from.is_empty() || !v.parent.is_empty() || v.cwd.is_empty() {
                continue;
            }
            let at = v.ask.as_ref().map_or(0, |a| a.ts);
            let alive = |c: &&Sess| at == 0 || (c.born <= at + 5000 && c.view.last >= at - 5000);
            let best = self
                .sessions
                .values()
                .filter(|c| c.view.agent == AgentTool::Claude && c.count > 0 && self.same_project(&c.view.key, &v.cwd))
                .filter(alive)
                .max_by_key(|c| c.view.last);
            if let Some(c) = best {
                found.push((v.key.clone(), c.view.key.clone()));
            }
        }
        for (key, from) in found {
            self.touch(&key, |s| (s.view.from, s.view.weak) = (from, true));
        }
    }

    // ---------- projects ----------

    /// Claude Code: the folder the session was opened in. The others: the project of whoever
    /// launched them or, if unknown, the Claude project that contains their working folder.
    fn project_of(&self, key: &str, depth: u8) -> String {
        let Some(s) = self.sessions.get(key) else { return String::new() };
        let v = &s.view;
        if v.agent == AgentTool::Claude {
            return project_key(if s.root.is_empty() { &v.cwd } else { &s.root });
        }
        let up = if v.parent.is_empty() { &v.from } else { &v.parent };
        if depth < 4 && self.sessions.contains_key(up) {
            return self.project_of(up, depth + 1);
        }
        let roots = self.sessions.values().filter(|c| c.view.agent == AgentTool::Claude).map(|c| if c.root.is_empty() { &c.view.cwd } else { &c.root });
        let best = roots.filter(|r| within(&v.cwd, r)).max_by_key(|r| r.len());
        project_key(best.unwrap_or(&v.cwd))
    }

    fn refresh_projects(&mut self) {
        let changed: Vec<(String, String)> =
            self.sessions.keys().map(|k| (k.clone(), self.project_of(k, 0))).filter(|(k, p)| self.sessions.get(k).is_some_and(|s| s.view.project != *p)).collect();
        for (key, project) in changed {
            self.touch(&key, |s| s.view.project = project);
        }
    }
}

/// "Task for Codex · <what the command says it does>".
fn task_for(tool: AgentTool, label: &str) -> String {
    let what = label.trim_start_matches("Bash").trim_start_matches("PowerShell").trim_start_matches(" · ");
    let head = if es() { format!("Encargo a {}", tool.name()) } else { format!("Task for {}", tool.name()) };
    if what.is_empty() {
        head
    } else {
        format!("{head} · {what}")
    }
}

// ---------------- where the transcripts are ----------------

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    // Links are skipped: an account's per-project folders may point to the normal ones.
    fs::read_dir(dir).map(|rd| rd.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect()).unwrap_or_default()
}

/// Conversation id, its transcript and, for a sub-agent, its owner and its .meta.json.
pub type ClaudeFile = (String, PathBuf, Option<(String, PathBuf)>);

/// Claude Code: <projects>/<project>/<session>.jsonl, in the normal place and in every account,
/// and its sub-agents in <session>/subagents/agent-<id>.jsonl (with the owner and the .meta.json).
pub fn claude_files() -> Vec<ClaudeFile> {
    let stem = |p: &Path| p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut out = Vec::new();
    for root in std::iter::once(paths::get().claude_projects.clone()).chain(paths::in_profiles("claude/projects")) {
        for project in subdirs(&root) {
            let Ok(rd) = fs::read_dir(&project) else { continue };
            for e in rd.flatten() {
                let path = e.path();
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    let owner = stem(&path);
                    let Ok(subs) = fs::read_dir(path.join("subagents")) else { continue };
                    for f in subs.flatten().map(|f| f.path()) {
                        let id = stem(&f);
                        if f.extension().is_some_and(|x| x == "jsonl") && id.starts_with("agent-") {
                            let meta = f.with_file_name(format!("{id}.meta.json"));
                            out.push((format!("{owner}/{id}"), f, Some((owner.clone(), meta))));
                        }
                    }
                } else if path.extension().is_some_and(|x| x == "jsonl") {
                    out.push((stem(&path), path, None));
                }
            }
        }
    }
    out
}

/// Codex: sessions/YYYY/MM/DD/rollout-<time>-<id>.jsonl; only the folders around today.
fn codex_files() -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let today = chrono::Local::now();
    for root in std::iter::once(paths::get().codex_sessions[0].clone()).chain(paths::in_profiles("codex/sessions")) {
        for d in -1..=1 {
            let day = today + chrono::Duration::days(d);
            let dir = root.join(day.format("%Y").to_string()).join(day.format("%m").to_string()).join(day.format("%d").to_string());
            let Ok(rd) = fs::read_dir(&dir) else { continue };
            for file in rd.flatten().map(|e| e.path()) {
                let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                // The id is the UUID at the end of the name.
                if file.extension().is_some_and(|x| x == "jsonl") && stem.starts_with("rollout-") && stem.len() > 44 && stem.is_char_boundary(stem.len() - 36) {
                    out.push((stem[stem.len() - 36..].to_string(), file));
                }
            }
        }
    }
    out
}

/// Antigravity: brain/<conversation>/.system_generated/logs/transcript.jsonl, IDE and CLI.
pub fn gemini_files() -> Vec<(String, PathBuf, bool)> {
    let mut out = Vec::new();
    for (i, conversations) in paths::get().gemini_conversations.iter().enumerate() {
        let Some(brain) = conversations.parent().map(|p| p.join("brain")) else { continue };
        for dir in subdirs(&brain) {
            let sid = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            out.push((sid, dir.join(".system_generated").join("logs").join("transcript.jsonl"), i == 0));
        }
    }
    out
}

// ---------------- kept by the app ----------------

/// The watcher, alive only while the Agents view polls it.
#[derive(Default)]
pub struct Agents(Mutex<Option<Watcher>>);

impl Agents {
    /// What changed after `since`; everything (with `reset`) when the page's watcher is gone
    /// or it asks for another time span.
    pub fn poll(&self, epoch: i64, since: i64, hours: u32) -> AgentsDelta {
        let mut guard = crate::engine::lock(&self.0);
        let fresh = !guard.as_ref().is_some_and(|w| w.hours == hours.clamp(1, 72));
        let w = if fresh { guard.insert(Watcher::new(hours)) } else { guard.as_mut().expect("checked above") };
        let reset = fresh || epoch != w.epoch;
        let mut delta = w.poll(if reset { 0 } else { since });
        delta.reset = reset;
        delta
    }

    pub fn image(&self, id: &str) -> Result<String> {
        let file = crate::engine::lock(&self.0).as_ref().and_then(|w| w.media.get(id).cloned());
        match file {
            Some(f) => Watcher::image_data(&f),
            None => Err(AppError(tr("The image is no longer available", "La imagen ya no está disponible").into())),
        }
    }

    pub fn stop(&self) {
        *crate::engine::lock(&self.0) = None;
    }

    /// Frees the transcripts kept in memory once the view stopped asking.
    pub fn gc(&self) {
        let mut guard = crate::engine::lock(&self.0);
        if guard.as_ref().is_some_and(|w| w.last_poll.elapsed() > IDLE_DROP) {
            *guard = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn watcher() -> Watcher {
        Watcher::new(4)
    }

    fn events(w: &Watcher) -> Vec<&AgentEvent> {
        let mut all: Vec<&AgentEvent> = w.events.values().collect();
        all.sort_by_key(|e| (e.ts, e.seq));
        all
    }

    #[test]
    fn cut_respects_characters() {
        assert_eq!(cut("añoñé", 10), "añoñé");
        assert_eq!(cut("añoñé", 3), "año\n… (+2)");
        assert_eq!(one_line("  a \n b\t c ", 20), "a b c");
        assert_eq!(one_line("abcdef", 3), "abc…");
    }

    #[test]
    fn paths_and_uris() {
        assert_eq!(uri_path("file:///C:/a%20b/c.png"), r"C:\a b\c.png");
        assert_eq!(uri_path(r"C:\x\y.png"), r"C:\x\y.png");
        assert!(within(r"c:\proj\game\sprites", r"C:\proj\game"));
        assert!(!within(r"C:\proj\gamemaker", r"C:\proj\game"));
        assert!(!within(r"C:\proj\game", ""));
        assert_eq!(json_string_in(r#"{"id":1,"cwd":"C:\\proj\\a \"b\"","x":2}"#, "cwd").as_deref(), Some(r#"C:\proj\a "b""#));
    }

    #[test]
    fn launch_commands() {
        assert_eq!(launches(r#""C:/x/codex.exe" exec -C C:/proj "do it""#), Some(AgentTool::Codex));
        assert_eq!(launches("codex exec --help"), None);
        assert_eq!(launches("cat log_codex_1.txt"), None);
        assert_eq!(launches(r#"agy -p "read the brief" > out.txt"#), Some(AgentTool::Gemini));
        assert_eq!(launches("agy --help"), None);
    }

    #[test]
    fn codex_turn() {
        let mut w = watcher();
        let key = w.add_session(AgentTool::Codex, "abc", false, 0, 0);
        for line in [
            r#"{"timestamp":"2026-12-17T15:45:20.441Z","ordinal":0,"type":"session_meta","payload":{"cwd":"C:\\proj\\game\\art","source":"exec"}}"#,
            r#"{"timestamp":"2026-12-17T15:45:20.444Z","ordinal":1,"type":"event_msg","payload":{"type":"task_started"}}"#,
            r#"{"timestamp":"2026-12-17T15:45:21.000Z","ordinal":2,"type":"response_item","payload":{"type":"message","role":"assistant"}}"#,
            r#"{"timestamp":"2026-12-17T15:45:21.756Z","ordinal":12,"type":"event_msg","payload":{"type":"item_completed","item":{"type":"UserMessage","id":"u1","content":[{"type":"text","text":"Read the brief and draw it"}]}}}"#,
            r#"{"timestamp":"2026-12-17T15:45:25.000Z","ordinal":15,"type":"event_msg","payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"c1","command":["pwsh","-c","dir"],"parsed_cmd":[{"cmd":"dir"}],"aggregated_output":"a.txt","exit_code":1}}}"#,
            r#"{"timestamp":"2026-12-17T15:45:26.000Z","ordinal":16,"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"total_tokens":1234}}}}"#,
            r#"{"timestamp":"2026-12-17T15:52:40.000Z","ordinal":118,"type":"event_msg","payload":{"type":"item_completed","item":{"type":"AgentMessage","id":"m1","content":[{"type":"Text","text":"Done."}],"phase":"final"}}}"#,
            r#"{"timestamp":"2026-12-17T15:52:42.253Z","ordinal":119,"type":"event_msg","payload":{"type":"task_complete","duration_ms":442000}}"#,
        ] {
            w.ingest(AgentTool::Codex, &key, line);
        }
        let s = &w.sessions[&key];
        assert!(s.headless && s.view.done);
        assert_eq!((s.view.cwd.as_str(), s.view.tokens, s.view.title.as_str()), (r"C:\proj\game\art", 1234, "Read the brief and draw it"));
        assert_eq!(s.view.ask.as_ref().map(|a| a.text.as_str()), Some("Read the brief and draw it"));
        assert_eq!(s.view.reply.as_ref().map(|a| a.text.as_str()), Some("Done."));
        let kinds: Vec<AgentKind> = events(&w).iter().map(|e| e.kind).collect();
        assert_eq!(kinds, [AgentKind::Status, AgentKind::User, AgentKind::Tool, AgentKind::Say, AgentKind::Status]);
        let cmd = &w.events[&format!("{key}:ic1")];
        assert_eq!((cmd.text.as_str(), cmd.out.as_str(), cmd.err), ("dir", "a.txt", true));
    }

    #[test]
    fn antigravity_steps_and_subagents() {
        let mut w = watcher();
        let parent = w.add_session(AgentTool::Gemini, "p1", false, 0, 0);
        let child = w.add_session(AgentTool::Gemini, "11111111-2222-3333-4444-555555555555", false, 0, 0);
        for line in [
            r#"{"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","status":"DONE","created_at":"2026-12-17T15:22:41Z","content":"<USER_REQUEST>\nRead lote_d.md\n</USER_REQUEST>\n<ADDITIONAL_METADATA>x</ADDITIONAL_METADATA>"}"#,
            r#"{"step_index":1,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-12-17T15:22:42Z","model":"gemini-x","thinking":"Looking.","content":"On it.","tool_calls":[{"name":"read_file","args":{"Path":"\"C:\\\\proj\\\\game\\\\art\\\\lote_d.md\""}}]}"#,
            r#"{"step_index":2,"source":"MODEL","type":"GENERIC","status":"DONE","created_at":"2026-12-17T15:22:44Z","content":"Created At: a\nCompleted At: b\nCreated the following subagent:\n{\n  \"conversationId\":  \"11111111-2222-3333-4444-555555555555\"\n}"}"#,
            r#"{"step_index":3,"source":"SYSTEM","type":"SYSTEM_MESSAGE","status":"DONE","created_at":"2026-12-17T15:24:08Z","content":"x\n<SYSTEM_MESSAGE>\n[Message] timestamp=1 sender=2 content=Failed to generate `a`\n</SYSTEM_MESSAGE>"}"#,
        ] {
            w.ingest(AgentTool::Gemini, &parent, line);
        }
        let s = &w.sessions[&parent].view;
        assert_eq!((s.title.as_str(), s.cwd.as_str(), s.model.as_str()), ("Read lote_d.md", r"C:\proj\game\art", "gemini-x"));
        assert_eq!(w.sessions[&child].view.parent, parent);
        let all = events(&w);
        assert_eq!(all.iter().map(|e| e.kind).collect::<Vec<_>>(), [AgentKind::User, AgentKind::Think, AgentKind::Say, AgentKind::Tool, AgentKind::Result, AgentKind::Status]);
        assert_eq!(all[3].text, r"Path: C:\proj\game\art\lote_d.md");
        assert!(all[4].text.starts_with("Created the following subagent"));
        assert!(all[5].err && all[5].text == "Failed to generate `a`");
    }

    #[test]
    fn claude_sub_agents_hang_from_whoever_launched_them() {
        let mut w = watcher();
        let main = w.add_session(AgentTool::Claude, "m1", false, 0, 0);
        w.ingest(AgentTool::Claude, &main, r#"{"isSidechain":false,"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Agent","input":{"description":"Moderation","prompt":"Add bans"}}]},"uuid":"a1","timestamp":"2026-12-17T16:20:43.000Z"}"#);
        let dir = std::env::temp_dir().join(format!("vertice-agents-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let sub = |w: &mut Watcher, id: &str, meta: &str| {
            let file = dir.join(format!("{id}.meta.json"));
            fs::write(&file, meta).unwrap();
            let key = w.add_session(AgentTool::Claude, &format!("m1/{id}"), false, 0, 0);
            w.sessions.get_mut(&key).unwrap().sub = Some(ClaudeSub { owner: "m1".into(), meta: file, tool_use: String::new(), depth: 1, done: false });
            w.read_claude_meta(&key);
            key
        };
        let a = sub(&mut w, "agent-a", r#"{"description":"Moderation: bans","toolUseId":"t1","spawnDepth":1,"model":"claude-x","finished":true}"#);
        w.ingest(
            AgentTool::Claude,
            &a,
            r#"{"isSidechain":true,"agentId":"a","type":"user","message":{"role":"user","content":"Add bans"},"uuid":"s1","timestamp":"2026-12-17T16:20:44.000Z"}"#,
        );
        w.ingest(AgentTool::Claude, &a, r#"{"isSidechain":true,"agentId":"a","type":"assistant","message":{"content":[{"type":"tool_use","id":"t2","name":"Agent","input":{"description":"Tests","prompt":"Write tests"}}]},"uuid":"s2","timestamp":"2026-12-17T16:20:45.000Z"}"#);
        let b = sub(&mut w, "agent-b", r#"{"description":"Tests","toolUseId":"t2","spawnDepth":2,"finished":false}"#);
        let _ = fs::remove_dir_all(&dir);
        let v = &w.sessions[&a].view;
        assert_eq!((v.parent.as_str(), v.title.as_str(), v.model.as_str(), v.done), (main.as_str(), "Moderation: bans", "claude-x", true));
        assert_eq!(v.ask.as_ref().map(|x| x.text.as_str()), Some("Add bans"));
        assert_eq!(w.events[&format!("{a}:s1")].label, tr("Task from Claude Code", "Encargo de Claude Code"));
        assert_eq!(w.sessions[&b].view.parent, a);
        assert!(!w.sessions[&b].view.done);
    }

    #[test]
    fn claude_tools_and_noise() {
        let mut w = watcher();
        let key = w.add_session(AgentTool::Claude, "c1", false, 0, 0);
        for line in [
            r#"{"type":"api-request","sessionId":"c1","params":{}}"#,
            r#"{"type":"ai-title","aiTitle":"Cave art","sessionId":"c1"}"#,
            r#"{"parentUuid":null,"isSidechain":false,"type":"user","message":{"role":"user","content":"fix it all"},"uuid":"u1","timestamp":"2026-12-17T16:15:32.000Z","cwd":"c:\\proj\\game"}"#,
            r#"{"parentUuid":"u1","isSidechain":false,"type":"user","isCompactSummary":true,"message":{"role":"user","content":"This session is being continued"},"uuid":"u9","timestamp":"2026-12-17T16:15:32.500Z"}"#,
            r#"{"parentUuid":"u1","isSidechain":false,"type":"user","isMeta":true,"message":{"role":"user","content":"<local-command-caveat>x"},"uuid":"u2","timestamp":"2026-12-17T16:15:33.000Z"}"#,
            r#"{"parentUuid":"u1","isSidechain":false,"type":"assistant","message":{"model":"claude-x","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"git status","description":"Check the tree"}}]},"uuid":"a1","timestamp":"2026-12-17T16:15:40.000Z"}"#,
            r#"{"parentUuid":"a1","isSidechain":false,"type":"user","message":{"role":"user","content":[{"tool_use_id":"t1","type":"tool_result","content":" M a.rs","is_error":false}]},"uuid":"u3","timestamp":"2026-12-17T16:15:41.000Z"}"#,
            r#"{"parentUuid":"u3","isSidechain":false,"type":"assistant","message":{"content":[{"type":"thinking","thinking":""},{"type":"text","text":"All clean."}]},"uuid":"a2","timestamp":"2026-12-17T16:15:50.000Z"}"#,
        ] {
            w.ingest(AgentTool::Claude, &key, line);
        }
        let s = &w.sessions[&key].view;
        assert_eq!((s.title.as_str(), s.cwd.as_str(), s.model.as_str()), ("Cave art", r"c:\proj\game", "claude-x"));
        let all = events(&w);
        assert_eq!(all.iter().map(|e| e.kind).collect::<Vec<_>>(), [AgentKind::User, AgentKind::Status, AgentKind::Tool, AgentKind::Say]);
        assert_eq!((all[2].label.as_str(), all[2].text.as_str(), all[2].out.as_str()), ("Bash · Check the tree", "git status", " M a.rs"));
        assert_eq!(s.ask.as_ref().map(|a| a.text.as_str()), Some("fix it all"));
        assert_eq!(s.reply.as_ref().map(|r| r.text.as_str()), Some("All clean."));
    }

    #[test]
    fn links_a_task_to_the_command_that_launched_it() {
        let mut w = watcher();
        let claude = w.add_session(AgentTool::Claude, "c1", false, i64::MAX, 0);
        let codex = w.add_session(AgentTool::Codex, "x1", false, 0, 0);
        w.sessions.get_mut(&claude).expect("session").root = r"C:\proj\game".to_string();
        for line in [
            r#"{"isSidechain":false,"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"bash run_fixes.sh 1","description":"Run Codex fixes brief 1"}}]},"uuid":"a1","timestamp":"2026-12-17T16:20:43.000Z","cwd":"c:\\proj\\game\\back"}"#,
            r#"{"isSidechain":false,"type":"assistant","message":{"content":[{"type":"tool_use","id":"t2","name":"Bash","input":{"command":"sleep 580; tail log_codex.txt","description":"Wait for Codex"}}]},"uuid":"a2","timestamp":"2026-12-17T16:20:50.000Z","cwd":"c:\\proj\\game\\back"}"#,
        ] {
            w.ingest(AgentTool::Claude, &claude, line);
        }
        w.ingest(AgentTool::Codex, &codex, r#"{"timestamp":"2026-12-17T16:20:44.000Z","ordinal":0,"type":"session_meta","payload":{"cwd":"C:\\proj\\game\\art","source":"exec"}}"#);
        w.ingest(
            AgentTool::Codex,
            &codex,
            r#"{"timestamp":"2026-12-17T16:20:48.000Z","ordinal":5,"type":"event_msg","payload":{"type":"item_completed","item":{"type":"UserMessage","id":"u1","content":[{"type":"text","text":"Do the fixes"}]}}}"#,
        );
        w.link_orphans();
        w.refresh_projects();
        let s = &w.sessions[&codex].view;
        assert_eq!((s.from.as_str(), s.weak, s.project.as_str()), (claude.as_str(), false, r"C:\proj\game"));
        let launch = &w.events[&format!("{claude}:tu:t1")];
        assert_eq!((launch.kind, launch.to), (AgentKind::Handoff, Some(AgentTool::Codex)));
        assert!(launch.label.ends_with("Run Codex fixes brief 1"));
        // The later command also names Codex, but it started after the task arrived.
        assert_eq!(w.events[&format!("{claude}:tu:t2")].kind, AgentKind::Tool);
        assert!(w.orphans.is_empty());
    }

    #[test]
    fn deduces_the_launcher_from_the_project() {
        let mut w = watcher();
        let claude = w.add_session(AgentTool::Claude, "c1", false, 2_000_000, 0);
        let other = w.add_session(AgentTool::Claude, "c2", false, 9_000_000, 0);
        let codex = w.add_session(AgentTool::Codex, "x1", false, 0, 0);
        for (key, root) in [(&claude, r"C:\proj\game"), (&other, r"C:\proj\web")] {
            w.touch(key, |s| (s.root, s.count) = (root.to_string(), 1));
        }
        w.touch(&codex, |s| {
            (s.headless, s.count, s.view.cwd) = (true, 1, r"C:\proj\game\art".to_string());
            s.view.ask = Some(AgentSaid { text: "x".into(), ts: 1_000_000 });
        });
        w.weak_link_all();
        w.refresh_projects();
        let s = &w.sessions[&codex].view;
        assert_eq!((s.from.as_str(), s.weak, s.project.as_str()), (claude.as_str(), true, r"C:\proj\game"));
        assert_eq!(w.sessions[&other].view.project, r"C:\proj\web");
    }

    #[test]
    fn a_message_read_twice_keeps_the_latest_text() {
        let mut w = watcher();
        let key = w.add_session(AgentTool::Codex, "x1", false, 0, 0);
        w.emit(&key, "u", Some(10), AgentKind::User, draft("Task", "do it"));
        w.emit(&key, "m", Some(20), AgentKind::Say, draft("Answer", ""));
        assert!(w.sessions[&key].view.reply.is_none());
        w.emit(&key, "m", Some(25), AgentKind::Say, draft("Answer", "done"));
        let v = &w.sessions[&key].view;
        assert_eq!(v.reply.as_ref().map(|r| (r.text.as_str(), r.ts)), Some(("done", 20)));
        assert_eq!(w.events.len(), 2);
        // An answer from before the current task does not come back.
        w.emit(&key, "u2", Some(30), AgentKind::User, draft("Task", "again"));
        w.emit(&key, "m", Some(31), AgentKind::Say, draft("Answer", "done."));
        assert!(w.sessions[&key].view.reply.is_none());
    }

    #[test]
    fn old_sessions_keep_their_last_events() {
        let mut w = watcher();
        let old = w.add_session(AgentTool::Codex, "old", false, 0, 0);
        let busy = w.add_session(AgentTool::Claude, "busy", false, 0, 0);
        for i in 0..20 {
            w.emit(&old, &format!("o{i}"), Some(i), AgentKind::Say, draft("Answer", "x"));
        }
        for i in 0..(MAX_EVENTS as i64 + 300) {
            w.emit(&busy, &format!("b{i}"), Some(1000 + i), AgentKind::Tool, draft("Bash", "x"));
        }
        let of = |key: &str| w.events.values().filter(|e| e.sid == key).count();
        assert_eq!(of(&old), KEEP_PER_SESSION);
        assert!(w.events.contains_key(&format!("{old}:o19")) && !w.events.contains_key(&format!("{old}:o0")));
        assert!(w.events.len() <= MAX_EVENTS + 200 && of(&busy) >= MAX_EVENTS - KEEP_PER_SESSION);
        assert!(!w.events.contains_key(&format!("{busy}:b0")));
    }

    #[test]
    fn delta_only_returns_what_changed() {
        let mut w = watcher();
        let key = w.add_session(AgentTool::Claude, "c1", false, 0, 0);
        w.emit(&key, "a", Some(1), AgentKind::Say, draft("Message", "one"));
        let first = w.delta(0);
        assert_eq!((first.sessions.len(), first.events.len()), (1, 1));
        assert!(w.delta(first.cursor).events.is_empty());
        w.emit(&key, "b", Some(2), AgentKind::Say, draft("Message", "two"));
        w.patch(&format!("{key}:a"), |e| e.out = "more".into());
        let next = w.delta(first.cursor);
        assert_eq!(next.events.iter().map(|e| e.text.as_str()).collect::<Vec<_>>(), ["one", "two"]);
        assert_eq!(next.sessions.len(), 1);
    }
}
