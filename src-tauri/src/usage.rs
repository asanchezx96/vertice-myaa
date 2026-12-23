//! Local token-usage scanners. Each provider keeps a per-file cache, so after the first full
//! scan only the bytes appended since last time are read.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::i18n::tr;
use crate::paths;
use crate::util::{day_of_iso, day_of_ms, hour_of_ms, iso_to_ms, list_files, mtime_ms, now_ms, write_atomic};

const CACHE_VERSION: u32 = 7;
/// Per-project totals cover the longest period the panel offers.
const PROJECT_DAYS: i64 = 90;
/// Below this many history lines that should carry usage, an unreadable batch is not
/// enough to say the format changed.
const FORMAT_MIN_LINES: u32 = 20;

#[derive(Serialize, Deserialize, Default, Clone, Copy, Debug, PartialEq, specta::Type)]
pub struct Counts {
    #[serde(rename = "in")]
    pub input: i64,
    pub out: i64,
    pub cr: i64,
    pub cw: i64,
    pub n: i64,
}

impl Counts {
    pub fn plus(&mut self, c: &Counts) {
        self.input += c.input;
        self.out += c.out;
        self.cr += c.cr;
        self.cw += c.cw;
        self.n += c.n;
    }

    pub fn total(&self) -> i64 {
        self.input + self.out + self.cr + self.cw
    }
}

/// { day: { model: counts } }
pub type Agg = BTreeMap<String, BTreeMap<String, Counts>>;

fn add(agg: &mut Agg, day: &str, model: &str, u: &Counts, sign: i64, count_req: bool) {
    let r = agg.entry(day.to_string()).or_default().entry(model.to_string()).or_default();
    r.input += sign * u.input;
    r.out += sign * u.out;
    r.cr += sign * u.cr;
    r.cw += sign * u.cw;
    if count_req {
        r.n += sign;
    }
}

/// Tokens in one hour: all (with cache) and input + output only.
#[derive(Serialize, Deserialize, Default, Clone, Copy, Debug, PartialEq, specta::Type)]
pub struct Hr {
    pub a: i64,
    pub io: i64,
}

/// What a conversation file says about itself, beyond the token totals.
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
struct Meta {
    /// First thing the user asked (or the tool's summary), clipped.
    title: Option<String>,
    /// First and last model call (ms).
    first: i64,
    last: i64,
    /// "YYYY-MM-DD HH" (local) → tokens.
    hours: BTreeMap<String, Hr>,
}

impl Meta {
    fn add(&mut self, ms: Option<i64>, c: &Counts, sign: i64) {
        let Some(ms) = ms else { return };
        if sign > 0 {
            self.first = if self.first == 0 { ms } else { self.first.min(ms) };
            self.last = self.last.max(ms);
        }
        if let Some(h) = hour_of_ms(ms) {
            let e = self.hours.entry(h).or_default();
            e.a += sign * (c.input + c.out + c.cr + c.cw);
            e.io += sign * (c.input + c.out);
        }
    }
}

/// A user's message as a short title: its first line, without tags or command echoes.
fn clip_title(t: &str) -> Option<String> {
    let t = t.trim();
    if t.is_empty() || t.starts_with('<') || t.starts_with("Caveat:") || t.starts_with("# AGENTS.md") {
        return None;
    }
    let line = t.lines().next().unwrap_or("").trim();
    let mut out: String = line.chars().take(90).collect();
    if line.chars().count() > 90 {
        out.push('…');
    }
    Some(out)
}

fn claude_title(line: &str) -> Option<String> {
    let v: Value = serde_json::from_str(line).ok()?;
    match v.get("type").and_then(Value::as_str)? {
        "summary" => v.get("summary").and_then(Value::as_str).and_then(clip_title),
        "user" if v.get("isMeta") != Some(&Value::Bool(true)) => match v.pointer("/message/content")? {
            Value::String(t) => clip_title(t),
            Value::Array(items) => {
                items.iter().filter(|i| i.get("type").and_then(Value::as_str) == Some("text")).find_map(|i| i.get("text").and_then(Value::as_str).and_then(clip_title))
            }
            _ => None,
        },
        _ => None,
    }
}

fn merge(target: &mut Agg, src: &Agg) {
    for (day, models) in src {
        let t = target.entry(day.clone()).or_default();
        for (m, c) in models {
            t.entry(m.clone()).or_default().plus(c);
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct ClaudeFile {
    offset: u64,
    /// Folder the conversation ran in (project).
    cwd: Option<String>,
    agg: Agg,
    last_key: Option<String>,
    /// Last response counted: (day, model, counts, time).
    last: Option<(String, String, Counts, Option<i64>)>,
    meta: Meta,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct CodexFile {
    offset: u64,
    rec: Agg,
    tc: Agg,
    model: Option<String>,
    last_total: Option<i64>,
    account: Option<String>,
    cwd: Option<String>,
    meta: Meta,
    /// Last model call: (model, counts). Its input is the context the next call re-reads.
    last_turn: Option<(String, Counts)>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct GeminiFile {
    sig: String,
    agg: Agg,
    meta: Meta,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Cache {
    v: u32,
    claude: HashMap<String, ClaudeFile>,
    codex: HashMap<String, CodexFile>,
    gemini: HashMap<String, GeminiFile>,
}

#[derive(Serialize, Default, Clone, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub claude: Agg,
    pub codex: Agg,
    pub gemini: Agg,
    pub codex_by_account: BTreeMap<String, Agg>,
    /// { project folder: { "claude" | "codex": agg } }, last PROJECT_DAYS days only.
    pub projects: BTreeMap<String, BTreeMap<String, Agg>>,
    /// { tool: { "YYYY-MM-DD HH": tokens } }, last PROJECT_DAYS days.
    pub hours: BTreeMap<String, BTreeMap<String, Hr>>,
    /// Conversations active in the last PROJECT_DAYS days.
    pub sessions: Vec<SessionView>,
}

#[derive(Serialize, Clone, specta::Type)]
pub struct SessionView {
    pub tool: &'static str,
    /// File name without extension (the tool's conversation id).
    pub id: String,
    pub cwd: Option<String>,
    pub title: Option<String>,
    pub first: i64,
    pub last: i64,
    /// Totals by model over the whole conversation.
    pub models: BTreeMap<String, Counts>,
    /// Last model call (model, counts): how much context each new message carries.
    pub turn: Option<(String, Counts)>,
}

/// What one pass over the new lines of a history saw: lines that should carry usage, and
/// how many of them were understood. Many seen and none understood = the format changed.
#[derive(Default, Clone, Copy)]
struct Seen {
    relevant: u32,
    understood: u32,
}
impl Seen {
    fn unknown(&self) -> bool {
        self.relevant >= FORMAT_MIN_LINES && self.understood == 0
    }
}

pub struct UsageScanner {
    file: PathBuf,
    cache: Cache,
    /// Providers whose history was last seen in a shape this code does not understand
    /// (kept until a later scan understands it again).
    unknown: BTreeMap<&'static str, bool>,
}

fn format_msg() -> &'static str {
    tr(
        "Unrecognized history format (a new version of the tool?): usage may be incomplete. Update Vértice.",
        "Formato de historial no reconocido (¿nueva versión de la herramienta?): el consumo puede salir incompleto. Actualiza Vértice.",
    )
}

/// "c:/x/y/" → "C:\\x\\y": one key per folder whatever the tool wrote.
pub fn project_key(cwd: &str) -> String {
    let mut s = cwd.trim().trim_start_matches(r"\\?\").replace('/', "\\");
    while s.len() > 3 && s.ends_with('\\') {
        s.pop();
    }
    let mut c: Vec<char> = s.chars().collect();
    if c.len() >= 2 && c[1] == ':' {
        c[0] = c[0].to_ascii_uppercase();
    }
    c.into_iter().collect()
}

impl UsageScanner {
    pub fn new(file: PathBuf) -> Self {
        let cache = fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice::<Cache>(&b).ok())
            .filter(|c| c.v == CACHE_VERSION)
            .unwrap_or(Cache { v: CACHE_VERSION, ..Default::default() });
        UsageScanner { file, cache, unknown: BTreeMap::new() }
    }

    fn note_format(&mut self, provider: &'static str, seen: Seen) {
        if seen.unknown() {
            self.unknown.insert(provider, true);
        } else if seen.understood > 0 {
            self.unknown.remove(provider);
        }
    }

    /// Scans all providers; returns the totals and an error message per failed provider.
    pub fn scan(&mut self) -> (Summary, BTreeMap<String, String>) {
        let mut errors = BTreeMap::new();
        let changed = self.scan_claude() | self.scan_codex() | self.scan_gemini(&mut errors);
        for p in self.unknown.keys() {
            errors.entry(p.to_string()).or_insert_with(|| format_msg().to_string());
        }
        if changed {
            if let Ok(b) = serde_json::to_vec(&self.cache) {
                let _ = write_atomic(&self.file, &b);
            }
        }
        (self.summary(), errors)
    }

    // ---------- Claude Code: ~/.claude/projects/**/*.jsonl ----------
    fn scan_claude(&mut self) -> bool {
        // The normal history plus the per-account VS Code folders (folders.rs).
        // open.ps1 links an account's per-project folders to the normal ones (shared history);
        // list_files does not follow those links, and each real folder is read once.
        let mut files = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for d in std::iter::once(paths::get().claude_projects.clone()).chain(paths::in_profiles("claude/projects")) {
            if !seen.insert(fs::canonicalize(&d).unwrap_or_else(|_| d.clone())) {
                continue;
            }
            list_files(&d, &|n| n.ends_with(".jsonl"), &mut files);
        }
        let (changed, seen) = self.scan_claude_files(files);
        self.note_format("claude", seen);
        changed
    }

    fn scan_claude_files(&mut self, files: Vec<PathBuf>) -> (bool, Seen) {
        let mut seen = Seen::default();
        let mut changed = prune(&mut self.cache.claude, &files);
        for f in files {
            let Ok(size) = fs::metadata(&f).map(|m| m.len()) else { continue };
            let key = f.to_string_lossy().into_owned();
            let s = self.cache.claude.entry(key).or_default();
            if size < s.offset {
                *s = ClaudeFile::default();
            }
            if size == s.offset {
                continue;
            }
            changed = true;
            s.offset = read_new_lines(&f, s.offset, |line| {
                if !line.contains("\"usage\"") {
                    if s.meta.title.is_none() && (line.contains("\"user\"") || line.contains("\"summary\"")) {
                        s.meta.title = claude_title(line);
                    }
                    return;
                }
                let relevant = line.contains("\"assistant\"");
                seen.relevant += relevant as u32;
                let Ok(j) = serde_json::from_str::<ClaudeLine>(line) else { return };
                if s.cwd.is_none() {
                    s.cwd = j.cwd.as_deref().filter(|c| !c.is_empty()).map(project_key);
                }
                let Some(m) = j.message.filter(|_| j.kind.as_deref() == Some("assistant")) else { return };
                let Some(u) = m.usage else { return };
                let Some(u) = u.known() else { return };
                seen.understood += relevant as u32;
                let model = m.model.unwrap_or_else(|| "unknown".into());
                if model == "<synthetic>" {
                    return;
                }
                let Some(day) = j.timestamp.as_deref().and_then(day_of_iso) else { return };
                let ms = j.timestamp.as_deref().and_then(iso_to_ms);
                let c = Counts { input: u.input_tokens, out: u.output_tokens, cr: u.cache_read_input_tokens, cw: u.cache_creation_input_tokens, n: 0 };
                let key = format!("{}:{}", m.id.unwrap_or_default(), j.request_id.unwrap_or_default());
                // One API response is written as several lines (one per content block) that
                // repeat the usage: keep only the latest copy of each response.
                if s.last_key.as_deref() == Some(key.as_str()) {
                    if let Some((d, mdl, prev, pms)) = &s.last {
                        add(&mut s.agg, d, mdl, prev, -1, false);
                        s.meta.add(*pms, prev, -1);
                    }
                    add(&mut s.agg, &day, &model, &c, 1, false);
                } else {
                    add(&mut s.agg, &day, &model, &c, 1, true);
                }
                s.meta.add(ms, &c, 1);
                s.last_key = Some(key);
                s.last = Some((day, model, c, ms));
            });
        }
        (changed, seen)
    }

    // ---------- Codex: ~/.codex/sessions/**/rollout-*.jsonl ----------
    fn scan_codex(&mut self) -> bool {
        let mut files = Vec::new();
        let dirs = paths::get().codex_sessions.iter().cloned().chain(paths::in_profiles("codex/sessions")).chain(paths::in_profiles("codex/archived_sessions"));
        for d in dirs {
            list_files(&d, &|n| n.ends_with(".jsonl"), &mut files);
        }
        let (changed, seen) = self.scan_codex_files(files);
        self.note_format("codex", seen);
        changed
    }

    fn scan_codex_files(&mut self, files: Vec<PathBuf>) -> (bool, Seen) {
        let mut seen = Seen::default();
        let mut changed = prune(&mut self.cache.codex, &files);
        for f in files {
            let Ok(size) = fs::metadata(&f).map(|m| m.len()) else { continue };
            let s = self.cache.codex.entry(f.to_string_lossy().into_owned()).or_default();
            if size < s.offset {
                *s = CodexFile::default();
            }
            if size == s.offset {
                continue;
            }
            changed = true;
            s.offset = read_new_lines(&f, s.offset, |line| {
                let wanted = ["\"token_usage_record\"", "\"token_count\"", "\"turn_context\"", "\"session_meta\"", "\"user_message\"", "\"role\":\"user\""];
                if !wanted.iter().any(|w| line.contains(w)) {
                    return;
                }
                let Ok(j) = serde_json::from_str::<Value>(line) else { return };
                let p = j.get("payload").cloned().unwrap_or(Value::Null);
                let s_str = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
                match j.get("type").and_then(Value::as_str) {
                    Some("session_meta") => {
                        s.account = s_str(&p, "creator_account_id").or_else(|| s_str(&p, "account_id")).or(s.account.take());
                        if let Some(c) = s_str(&p, "cwd") {
                            s.cwd = Some(project_key(&c));
                        }
                        return;
                    }
                    Some("turn_context") => {
                        if let Some(m) = s_str(&p, "model") {
                            s.model = Some(m);
                        }
                        if s.cwd.is_none() {
                            s.cwd = s_str(&p, "cwd").map(|c| project_key(&c));
                        }
                        return;
                    }
                    _ => {}
                }
                // What the user asked: an event (older Codex) or a message item (newer).
                if p.get("type").and_then(Value::as_str) == Some("user_message") {
                    if s.meta.title.is_none() {
                        s.meta.title = p.get("message").and_then(Value::as_str).and_then(clip_title);
                    }
                    return;
                }
                if p.get("type").and_then(Value::as_str) == Some("message") && p.get("role").and_then(Value::as_str) == Some("user") {
                    if s.meta.title.is_none() {
                        s.meta.title = p
                            .get("content")
                            .and_then(Value::as_array)
                            .into_iter()
                            .flatten()
                            .filter(|c| c.get("type").and_then(Value::as_str) == Some("input_text"))
                            .find_map(|c| c.get("text").and_then(Value::as_str).and_then(clip_title));
                    }
                    return;
                }
                let Some(day) = j.get("timestamp").and_then(Value::as_str).and_then(day_of_iso) else { return };
                let ms = j.get("timestamp").and_then(Value::as_str).and_then(iso_to_ms);
                if j.get("type").and_then(Value::as_str) == Some("token_usage_record") {
                    seen.relevant += 1;
                    if let Some(u) = p.get("usage").filter(|u| codex_known(u)) {
                        seen.understood += 1;
                        let model = s_str(&p, "model").or(s.model.clone()).unwrap_or_else(|| "unknown".into());
                        let c = codex_counts(u);
                        add(&mut s.rec, &day, &model, &c, 1, true);
                        s.last_turn = Some((model.clone(), c));
                        s.meta.add(ms, &c, 1);
                    }
                } else if p.get("type").and_then(Value::as_str) == Some("token_count") {
                    seen.relevant += 1;
                    // The first count of a session comes with no info yet: not a format change.
                    if p.get("info").is_some_and(Value::is_null) {
                        seen.relevant -= 1;
                        return;
                    }
                    let Some(last) = p.pointer("/info/last_token_usage").filter(|u| codex_known(u)) else { return };
                    seen.understood += 1;
                    let tot = p.pointer("/info/total_token_usage/total_tokens").and_then(Value::as_i64);
                    if tot.is_some() && tot == s.last_total {
                        return; // repeated snapshot, nothing new
                    }
                    s.last_total = tot;
                    let model = s.model.clone().unwrap_or_else(|| "unknown".into());
                    let c = codex_counts(last);
                    add(&mut s.tc, &day, &model, &c, 1, true);
                    s.last_turn = Some((model.clone(), c));
                    // A log with usage records counts those (see summary); avoid doubling.
                    if s.rec.is_empty() {
                        s.meta.add(ms, &c, 1);
                    }
                }
            });
        }
        (changed, seen)
    }

    // ---------- Antigravity (Gemini): ~/.gemini/antigravity*/conversations/*.db ----------
    fn scan_gemini(&mut self, errors: &mut BTreeMap<String, String>) -> bool {
        let mut files = Vec::new();
        for d in &paths::get().gemini_conversations {
            list_files(d, &|n| n.ends_with(".db"), &mut files);
        }
        let mut changed = prune(&mut self.cache.gemini, &files);
        let mut seen = Seen::default();
        for f in files {
            let wal = PathBuf::from(format!("{}-wal", f.display()));
            let sig = format!(
                "{}:{}:{}:{}",
                mtime_ms(&f).unwrap_or(0),
                fs::metadata(&f).map(|m| m.len()).unwrap_or(0),
                mtime_ms(&wal).unwrap_or(0),
                fs::metadata(&wal).map(|m| m.len()).unwrap_or(0)
            );
            let key = f.to_string_lossy().into_owned();
            if self.cache.gemini.get(&key).is_some_and(|g| g.sig == sig) {
                continue;
            }
            match read_antigravity_db(&f) {
                Ok((agg, meta, s)) => {
                    seen.relevant += s.relevant;
                    seen.understood += s.understood;
                    self.cache.gemini.insert(key, GeminiFile { sig, agg, meta });
                    changed = true;
                }
                Err(e) => {
                    errors.insert("gemini".into(), e);
                }
            }
        }
        self.note_format("gemini", seen);
        changed
    }

    fn summary(&self) -> Summary {
        let mut out = Summary::default();
        let since = crate::util::day_of_ms(crate::util::now_ms() - PROJECT_DAYS * 86_400_000).unwrap_or_default();
        let mut project = |cwd: &Option<String>, tool: &str, a: &Agg| {
            let Some(cwd) = cwd else { return };
            let recent: Agg = a.range(since.clone()..).map(|(k, v)| (k.clone(), v.clone())).collect();
            if !recent.is_empty() {
                merge(out.projects.entry(cwd.clone()).or_default().entry(tool.into()).or_default(), &recent);
            }
        };
        for s in self.cache.claude.values() {
            project(&s.cwd, "claude", &s.agg);
        }
        for s in self.cache.codex.values() {
            project(&s.cwd, "codex", if s.rec.is_empty() { &s.tc } else { &s.rec });
        }
        // Hours and conversations of the same period.
        let since_ms = now_ms() - PROJECT_DAYS * 86_400_000;
        let mut add_meta = |tool: &'static str, file: &str, cwd: &Option<String>, a: &Agg, m: &Meta, turn: Option<(String, Counts)>| {
            let hrs = out.hours.entry(tool.into()).or_default();
            for (k, h) in m.hours.range(since.clone()..) {
                let e = hrs.entry(k.clone()).or_default();
                e.a += h.a;
                e.io += h.io;
            }
            if m.last >= since_ms {
                let mut models: BTreeMap<String, Counts> = BTreeMap::new();
                for day in a.values() {
                    for (mdl, c) in day {
                        let t = models.entry(mdl.clone()).or_default();
                        t.input += c.input;
                        t.out += c.out;
                        t.cr += c.cr;
                        t.cw += c.cw;
                        t.n += c.n;
                    }
                }
                let id = Path::new(file).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                out.sessions.push(SessionView { tool, id, cwd: cwd.clone(), title: m.title.clone(), first: m.first, last: m.last, models, turn });
            }
        };
        for (f, s) in &self.cache.claude {
            add_meta("claude", f, &s.cwd, &s.agg, &s.meta, s.last.as_ref().map(|l| (l.1.clone(), l.2)));
        }
        for (f, s) in &self.cache.codex {
            add_meta("codex", f, &s.cwd, if s.rec.is_empty() { &s.tc } else { &s.rec }, &s.meta, s.last_turn.clone());
        }
        for (f, s) in &self.cache.gemini {
            add_meta("gemini", f, &None, &s.agg, &s.meta, None);
        }
        for s in self.cache.claude.values() {
            merge(&mut out.claude, &s.agg);
        }
        for s in self.cache.codex.values() {
            let a = if s.rec.is_empty() { &s.tc } else { &s.rec };
            merge(&mut out.codex, a);
            if let Some(acc) = &s.account {
                merge(out.codex_by_account.entry(acc.clone()).or_default(), a);
            }
        }
        for s in self.cache.gemini.values() {
            merge(&mut out.gemini, &s.agg);
        }
        out
    }
}

/// What the chat has spent, by tool. Claude Code and Codex are run there without a history of
/// their own, so there is nothing to scan: each answer is added as it ends.
pub struct ChatUsage {
    file: PathBuf,
    used: BTreeMap<String, Agg>,
}

impl ChatUsage {
    pub fn load(file: PathBuf) -> Self {
        let used = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        ChatUsage { file, used }
    }

    pub fn add(&mut self, tool: &str, day: &str, model: &str, c: &Counts) {
        self.used.entry(tool.into()).or_default().entry(day.into()).or_default().entry(model.into()).or_default().plus(c);
        let done = serde_json::to_vec(&self.used).map_err(|e| e.to_string()).and_then(|b| write_atomic(&self.file, &b).map_err(|e| e.to_string()));
        if let Err(e) = done {
            crate::util::log(format!("Could not save the usage of the chat: {e}"));
        }
    }

    pub fn all(&self) -> BTreeMap<String, Agg> {
        self.used.clone()
    }
}

#[derive(Deserialize)]
struct ClaudeLine {
    #[serde(rename = "type")]
    kind: Option<String>,
    timestamp: Option<String>,
    #[serde(rename = "requestId")]
    request_id: Option<String>,
    cwd: Option<String>,
    message: Option<ClaudeMsg>,
}
#[derive(Deserialize)]
struct ClaudeMsg {
    id: Option<String>,
    model: Option<String>,
    usage: Option<ClaudeUsage>,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct ClaudeUsage {
    input_tokens: Option<i64>,
    output_tokens: Option<i64>,
    cache_read_input_tokens: i64,
    cache_creation_input_tokens: i64,
}
struct KnownUsage {
    input_tokens: i64,
    output_tokens: i64,
    cache_read_input_tokens: i64,
    cache_creation_input_tokens: i64,
}
impl ClaudeUsage {
    /// Only a usage block with the token fields this code reads (otherwise the format changed).
    fn known(self) -> Option<KnownUsage> {
        Some(KnownUsage {
            input_tokens: self.input_tokens?,
            output_tokens: self.output_tokens?,
            cache_read_input_tokens: self.cache_read_input_tokens,
            cache_creation_input_tokens: self.cache_creation_input_tokens,
        })
    }
}

pub(crate) fn codex_known(u: &Value) -> bool {
    u.get("input_tokens").is_some_and(Value::is_i64) || u.get("output_tokens").is_some_and(Value::is_i64)
}

/// OpenAI counts cached tokens inside input_tokens: split them out to match Claude's shape.
pub(crate) fn codex_counts(u: &Value) -> Counts {
    let g = |k: &str| u.get(k).and_then(Value::as_i64).unwrap_or(0);
    let cached = g("cached_input_tokens");
    Counts { input: (g("input_tokens") - cached).max(0), out: g("output_tokens"), cr: cached, cw: g("cache_write_input_tokens"), n: 0 }
}

/// Drops cache entries for files that no longer exist. Returns whether any was dropped.
fn prune<T>(map: &mut HashMap<String, T>, files: &[PathBuf]) -> bool {
    let set: HashSet<String> = files.iter().map(|f| f.to_string_lossy().into_owned()).collect();
    let before = map.len();
    map.retain(|k, _| set.contains(k));
    map.len() != before
}

/// Reads the complete lines appended to `file` after byte `offset` and returns the new
/// offset (just past the last newline), so a half-written last line is read next time.
pub(crate) fn read_new_lines(file: &Path, offset: u64, mut on_line: impl FnMut(&str)) -> u64 {
    let Ok(mut fh) = File::open(file) else { return offset };
    if fh.seek(SeekFrom::Start(offset)).is_err() {
        return offset;
    }
    let mut consumed = offset;
    let mut carry: Vec<u8> = Vec::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = match fh.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        carry.extend_from_slice(&buf[..n]);
        let mut start = 0;
        while let Some(pos) = carry[start..].iter().position(|&b| b == b'\n') {
            let end = start + pos;
            if end > start {
                on_line(&String::from_utf8_lossy(&carry[start..end]));
            }
            consumed += (end + 1 - start) as u64;
            start = end + 1;
        }
        carry.drain(..start);
    }
    consumed
}

// ---- minimal protobuf reader (no schema) ----

enum Pb<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
}

fn pb_decode(buf: &[u8]) -> Option<Vec<(u64, Pb<'_>)>> {
    let mut out = Vec::new();
    let mut i = 0usize;
    let varint = |i: &mut usize| -> Option<u64> {
        let mut r: u64 = 0;
        let mut shift = 0;
        loop {
            let b = *buf.get(*i)?;
            *i += 1;
            r |= ((b & 0x7f) as u64).checked_shl(shift).unwrap_or(0);
            shift += 7;
            if b & 0x80 == 0 {
                return Some(r);
            }
            if shift > 63 {
                return None;
            }
        }
    };
    while i < buf.len() {
        let key = varint(&mut i)?;
        let (f, t) = (key >> 3, key & 7);
        if f == 0 {
            return None;
        }
        match t {
            0 => out.push((f, Pb::Varint(varint(&mut i)?))),
            2 => {
                let l = varint(&mut i)? as usize;
                let end = i.checked_add(l).filter(|&e| e <= buf.len())?;
                out.push((f, Pb::Bytes(&buf[i..end])));
                i = end;
            }
            1 => i += 8,
            5 => i += 4,
            _ => return None,
        }
    }
    Some(out)
}

fn pb_msg<'a>(fields: &[(u64, Pb<'a>)], f: u64) -> Option<Vec<(u64, Pb<'a>)>> {
    fields.iter().find(|x| x.0 == f).and_then(|x| if let Pb::Bytes(b) = x.1 { pb_decode(b) } else { None })
}
fn pb_num(fields: &[(u64, Pb<'_>)], f: u64) -> i64 {
    fields.iter().find(|x| x.0 == f).map(|x| if let Pb::Varint(v) = x.1 { v as i64 } else { 0 }).unwrap_or(0)
}
fn pb_str(fields: &[(u64, Pb<'_>)], f: u64) -> Option<String> {
    fields.iter().find(|x| x.0 == f).and_then(|x| if let Pb::Bytes(b) = x.1 { Some(String::from_utf8_lossy(b).into_owned()) } else { None })
}

/// Antigravity keeps one SQLite db per conversation. gen_metadata rows hold one model call
/// each; field 1.4 carries the token counters (2=input, 3=output, 5=cached input, 9=thinking).
/// Rows carry no timestamp, so each call is dated by interpolating over the step timestamps.
/// The format is internal and undocumented, hence "approximate" in the UI.
fn read_antigravity_db(file: &Path) -> Result<(Agg, Meta, Seen), String> {
    use rusqlite::{Connection, OpenFlags};
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let mut tmp: Option<PathBuf> = None;
    let conn = match Connection::open_with_flags(file, flags).and_then(|c| c.query_row("SELECT 1", [], |_| Ok(())).map(|_| c)) {
        Ok(c) => c,
        Err(_) => {
            // locked by the running app: read a copy
            let t = std::env::temp_dir().join(format!("agy-{}-{}", std::process::id(), file.file_name().unwrap_or_default().to_string_lossy()));
            fs::copy(file, &t).map_err(|e| e.to_string())?;
            let _ = fs::copy(format!("{}-wal", file.display()), format!("{}-wal", t.display()));
            tmp = Some(t.clone());
            Connection::open_with_flags(&t, flags).map_err(|e| e.to_string())?
        }
    };
    let result = (|| -> rusqlite::Result<(Agg, Meta, Seen)> {
        let mut step_ts: Vec<i64> = Vec::new();
        let mut st = conn.prepare("SELECT metadata FROM steps ORDER BY idx")?;
        for blob in st.query_map([], |r| r.get::<_, Option<Vec<u8>>>(0))?.flatten().flatten() {
            let ts = pb_decode(&blob).and_then(|top| pb_msg(&top, 1)).map(|m| pb_num(&m, 1)).unwrap_or(0);
            if ts > 1_500_000_000 {
                step_ts.push(ts);
            }
        }
        let mut st = conn.prepare("SELECT data FROM gen_metadata ORDER BY idx")?;
        let gens: Vec<Vec<u8>> = st.query_map([], |r| r.get::<_, Option<Vec<u8>>>(0))?.flatten().map(Option::unwrap_or_default).collect();
        let file_day = mtime_ms(file).and_then(day_of_ms).unwrap_or_default();
        let mut agg = Agg::new();
        let mut meta = Meta::default();
        let mut seen = Seen::default();
        let last = gens.len().saturating_sub(1).max(1) as f64;
        for (k, data) in gens.iter().enumerate() {
            seen.relevant += 1;
            let Some(top) = pb_decode(data).and_then(|f| pb_msg(&f, 1)) else { continue };
            let Some(u) = pb_msg(&top, 4) else { continue };
            seen.understood += 1;
            let model = pb_str(&top, 21).or_else(|| pb_str(&top, 19)).unwrap_or_else(|| "Gemini".into());
            let ms = (!step_ts.is_empty()).then(|| {
                let idx = ((k as f64 * (step_ts.len() - 1) as f64) / last).round() as usize;
                step_ts[idx.min(step_ts.len() - 1)] * 1000
            });
            let day = ms.and_then(day_of_ms).unwrap_or_else(|| file_day.clone());
            let c = Counts { input: pb_num(&u, 2), out: pb_num(&u, 3) + pb_num(&u, 9), cr: pb_num(&u, 5), cw: 0, n: 0 };
            add(&mut agg, &day, &model, &c, 1, true);
            meta.add(ms, &c, 1);
        }
        Ok((agg, meta, seen))
    })();
    drop(conn);
    if let Some(t) = tmp {
        for suffix in ["", "-wal", "-shm"] {
            let _ = fs::remove_file(format!("{}{suffix}", t.display()));
        }
    }
    result.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_chat_spends_adds_up_and_is_kept() {
        let file = std::env::temp_dir().join(format!("vertice-chat-usage-{}.json", std::process::id()));
        let c = Counts { input: 5, out: 2, cr: 30, cw: 1, n: 1 };
        let mut u = ChatUsage::load(file.clone());
        u.add("claude", "2026-12-22", "m", &c);
        u.add("claude", "2026-12-22", "m", &c);
        u.add("codex", "2026-12-23", "g", &c);
        let all = ChatUsage::load(file.clone()).all();
        assert_eq!(all["claude"]["2026-12-22"]["m"], Counts { input: 10, out: 4, cr: 60, cw: 2, n: 2 });
        assert_eq!(all["codex"]["2026-12-23"]["g"].total(), 38);
        fs::remove_file(&file).unwrap();
    }

    #[test]
    fn pb_roundtrip() {
        // field 1 (len) -> { field 4 (len) -> { 2: 150, 3: 7 } }
        let inner = [0x10, 0x96, 0x01, 0x18, 0x07];
        let mut mid = vec![0x22, inner.len() as u8];
        mid.extend_from_slice(&inner);
        let mut top = vec![0x0a, mid.len() as u8];
        top.extend_from_slice(&mid);
        let f = pb_decode(&top).unwrap();
        let u = pb_msg(&pb_msg(&f, 1).unwrap(), 4).unwrap();
        assert_eq!(pb_num(&u, 2), 150);
        assert_eq!(pb_num(&u, 3), 7);
    }

    fn tmp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vertice-usage-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn scanner(dir: &Path) -> UsageScanner {
        UsageScanner::new(dir.join("cache.json"))
    }

    #[test]
    fn project_keys() {
        assert_eq!(project_key("c:/proyectos/alex/"), r"C:\proyectos\alex");
        assert_eq!(project_key(r"\\?\C:\x"), r"C:\x");
        assert_eq!(project_key(r"C:\"), r"C:\");
    }

    /// One response written as several lines counts once; its folder becomes the project.
    #[test]
    fn claude_history() {
        let dir = tmp_dir("claude");
        let f = dir.join("s.jsonl");
        let line = |out: i64| {
            format!(
                r#"{{"type":"assistant","timestamp":"2026-12-15T12:00:00Z","requestId":"r1","cwd":"c:\\p\\vertice","message":{{"id":"m1","model":"claude-opus-5-5","usage":{{"input_tokens":10,"output_tokens":{out},"cache_read_input_tokens":100,"cache_creation_input_tokens":5}}}}}}"#
            )
        };
        let ask =
            r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"<command-name>/x</command-name>"},{"type":"text","text":"Arregla el login\nporfa"}]}}"#;
        fs::write(&f, format!("{ask}\n{}\n{}\n{{\"type\":\"user\"}}\n", line(1), line(7))).unwrap();
        let mut sc = scanner(&dir);
        let (changed, seen) = sc.scan_claude_files(vec![f.clone()]);
        assert!(changed);
        assert_eq!((seen.relevant, seen.understood), (2, 2));
        let sum = sc.summary();
        let day = day_of_iso("2026-12-15T12:00:00Z").unwrap();
        let c = sum.claude[&day]["claude-opus-5-5"];
        assert_eq!((c.input, c.out, c.cr, c.cw, c.n), (10, 7, 100, 5, 1));
        let file = &sc.cache.claude[&f.to_string_lossy().into_owned()];
        assert_eq!(file.cwd.as_deref(), Some(r"C:\p\vertice"));
        assert_eq!(file.meta.title.as_deref(), Some("Arregla el login"));
        let last = file.last.as_ref().unwrap();
        assert_eq!((last.1.as_str(), last.2.out), ("claude-opus-5-5", 7), "the last call is the latest copy");
        let hour = hour_of_ms(iso_to_ms("2026-12-15T12:00:00Z").unwrap()).unwrap();
        assert_eq!(file.meta.hours[&hour], Hr { a: 122, io: 17 }, "the repeated line replaces the first copy");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn claude_history_in_an_unknown_shape() {
        let dir = tmp_dir("claude-odd");
        let f = dir.join("s.jsonl");
        let odd = r#"{"type":"assistant","timestamp":"2026-12-15T12:00:00Z","message":{"model":"x","usage":{"tokens_in":10,"tokens_out":7}}}"#;
        fs::write(&f, format!("{odd}\n").repeat(FORMAT_MIN_LINES as usize)).unwrap();
        let mut sc = scanner(&dir);
        let (_, seen) = sc.scan_claude_files(vec![f]);
        assert!(seen.unknown());
        sc.note_format("claude", seen);
        assert!(sc.unknown.contains_key("claude"));
        let _ = fs::remove_dir_all(dir);
    }

    /// Codex: cached tokens come out of input, repeated snapshots count once, the folder
    /// comes from session_meta.
    #[test]
    fn codex_history() {
        let dir = tmp_dir("codex");
        let f = dir.join("rollout-a.jsonl");
        let tc = r#"{"timestamp":"2026-12-15T12:00:00Z","type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":100,"cached_input_tokens":60,"output_tokens":9},"total_token_usage":{"total_tokens":109}}}}"#;
        let lines = [
            r#"{"timestamp":"2026-12-15T12:00:00Z","type":"session_meta","payload":{"cwd":"C:\\p\\api","account_id":"acc"}}"#,
            r#"{"timestamp":"2026-12-15T12:00:00Z","type":"turn_context","payload":{"model":"gpt-6.2-sol"}}"#,
            r#"{"timestamp":"2026-12-15T12:00:00Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>x</environment_context>"},{"type":"input_text","text":"haz el logo\n"}]}}"#,
            r#"{"timestamp":"2026-12-15T12:00:00Z","type":"event_msg","payload":{"type":"token_count","info":null}}"#,
            tc,
            tc,
        ];
        fs::write(&f, lines.join("\n") + "\n").unwrap();
        let mut sc = scanner(&dir);
        let (_, seen) = sc.scan_codex_files(vec![f]);
        assert_eq!((seen.relevant, seen.understood), (2, 2));
        let sum = sc.summary();
        let day = day_of_iso("2026-12-15T12:00:00Z").unwrap();
        let c = sum.codex[&day]["gpt-6.2-sol"];
        assert_eq!((c.input, c.cr, c.out, c.n), (40, 60, 9, 1));
        assert_eq!(sum.codex_by_account["acc"][&day]["gpt-6.2-sol"].n, 1);
        let turn = sc.cache.codex.values().next().unwrap().last_turn.clone().unwrap();
        assert_eq!((turn.0.as_str(), turn.1.input + turn.1.cr), ("gpt-6.2-sol", 100), "the context of the last call");
        assert_eq!(sc.cache.codex.values().next().unwrap().meta.title.as_deref(), Some("haz el logo"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn partial_lines_wait_for_newline() {
        let dir = std::env::temp_dir().join(format!("aitk-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.jsonl");
        fs::write(&f, "one\ntwo\nthr").unwrap();
        let mut seen = Vec::new();
        let off = read_new_lines(&f, 0, |l| seen.push(l.to_string()));
        assert_eq!(seen, ["one", "two"]);
        assert_eq!(off, 8);
        fs::write(&f, "one\ntwo\nthree\n").unwrap();
        let mut seen2 = Vec::new();
        read_new_lines(&f, off, |l| seen2.push(l.to_string()));
        assert_eq!(seen2, ["three"]);
        let _ = fs::remove_dir_all(dir);
    }

    /// open.ps1 links an account's project folder to the normal one: the scan must not
    /// follow that link, or the same conversations would count twice.
    #[cfg(windows)]
    #[test]
    fn junctions_are_not_followed() {
        let dir = std::env::temp_dir().join(format!("aitk-junction-{}", std::process::id()));
        let real = dir.join("normal").join("proj");
        let acc = dir.join("account");
        fs::create_dir_all(&real).unwrap();
        fs::create_dir_all(&acc).unwrap();
        fs::write(real.join("s.jsonl"), "x\n").unwrap();
        let ok = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(acc.join("proj")).arg(&real).output().unwrap().status.success();
        assert!(ok);
        let mut files = Vec::new();
        list_files(&acc, &|n| n.ends_with(".jsonl"), &mut files);
        assert!(files.is_empty(), "{files:?}");
        let _ = fs::remove_dir_all(dir);
    }
}
