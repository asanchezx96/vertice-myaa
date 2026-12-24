//! When an agent working for the user in another window, Claude Code or Codex, ends a long turn or
//! stops to ask them something: the watcher (watch.rs) tells it with a notice. It is read at the
//! end of the transcripts they write, as agents.rs does for the Agents view; this one is always
//! at it, so it keeps nothing but how each turn goes.
//!
//! Only the conversations of the user: not the agents launched by others, nor the chat's own.
//! Antigravity does not write down when it ends.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::folders::within;
use crate::paths;
use crate::usage::read_new_lines;
use crate::util::{iso_to_ms, mtime_ms, now_ms};

/// A shorter turn is not worth a notice: the user has not gone anywhere.
const LONG: i64 = 60_000;
/// After its last word it may still go on.
const SETTLE: i64 = 4_000;
/// It left something running that will wake it up.
const HOLD: i64 = 3 * 60_000;
/// A question is shown at once; a change that is not made this soon is waiting for permission.
const ASKS_AFTER: i64 = 5_000;
const STUCK_AFTER: i64 = 40_000;
/// Of a conversation seen for the first time, what is read of its end.
const TAIL: u64 = 512 << 10;
const FRESH: i64 = 10 * 60_000;
const FORGET: i64 = 12 * 3_600_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Who {
    Claude,
    Codex,
}

impl Who {
    pub fn name(self) -> &'static str {
        match self {
            Who::Claude => "Claude Code",
            Who::Codex => "Codex",
        }
    }
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum What {
    Ended,
    /// It asks something, or shows a plan.
    Asks,
    /// It needs permission to change a file.
    Permit,
}

#[derive(Debug, PartialEq)]
pub struct News {
    pub who: Who,
    pub what: What,
    pub cwd: String,
    /// Its last words, or what it asks.
    pub text: String,
}

struct Turn {
    who: Who,
    offset: u64,
    skip_first: bool,
    cwd: String,
    /// When the user asked, while it works.
    asked: Option<i64>,
    ended: Option<i64>,
    text: String,
    /// Tools that have not answered: id, name and since when.
    pending: Vec<(String, String, i64)>,
    /// Things left running since the user asked.
    behind: u32,
    told: String,
    /// Not a conversation of the user.
    not_theirs: bool,
}

fn str_of<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

/// The tools of Claude Code that launch another agent, in front or behind.
const AGENTS: [&str; 3] = ["Agent", "Task", "Workflow"];

fn said(content: &Value) -> &str {
    content.as_str().or_else(|| content.as_array()?.iter().find_map(|b| b["text"].as_str())).unwrap_or("")
}

/// What the user wrote in a line of a transcript of Claude Code; none if they did not write it.
pub fn prompt(o: &Value) -> Option<&str> {
    if o["type"] != "user" || o["isSidechain"] == true || o["isMeta"] == true || o["isCompactSummary"] == true {
        return None;
    }
    let text = said(&o["message"]["content"]).trim();
    // What the program adds around the conversation has the shape of a mark.
    (!text.is_empty() && !text.starts_with('<') && !text.starts_with("[Request interrupted")).then_some(text)
}

impl Turn {
    fn new(who: Who, offset: u64) -> Turn {
        Turn {
            who,
            offset,
            skip_first: offset > 0,
            cwd: String::new(),
            asked: None,
            ended: None,
            text: String::new(),
            pending: Vec::new(),
            behind: 0,
            told: String::new(),
            not_theirs: false,
        }
    }

    fn begins(&mut self, at: i64) {
        (self.asked, self.ended, self.behind) = (Some(at), None, 0);
        self.pending.clear();
        self.text.clear();
    }

    fn drops(&mut self) {
        (self.asked, self.ended) = (None, None);
        self.pending.clear();
    }

    fn read(&mut self, line: &str) {
        match self.who {
            Who::Claude => self.claude(line),
            Who::Codex => self.codex(line),
        }
    }

    fn claude(&mut self, line: &str) {
        if !line.contains(r#""type":"user""#) && !line.contains(r#""type":"assistant""#) {
            return;
        }
        let Ok(o) = serde_json::from_str::<Value>(line) else { return };
        if o["isSidechain"] == true || o["isMeta"] == true || o["isCompactSummary"] == true {
            return;
        }
        let Some(at) = o["timestamp"].as_str().and_then(iso_to_ms) else { return };
        // Launched by a program, not by the user.
        self.not_theirs |= str_of(&o, "entrypoint").starts_with("sdk");
        if !str_of(&o, "cwd").is_empty() {
            self.cwd = str_of(&o, "cwd").into();
        }
        let content = &o["message"]["content"];
        let blocks = content.as_array().map(Vec::as_slice).unwrap_or_default();
        match str_of(&o, "type") {
            "user" => {
                for b in blocks.iter().filter(|b| b["type"] == "tool_result") {
                    let Some(i) = self.pending.iter().position(|p| p.0 == str_of(b, "tool_use_id")) else { continue };
                    let (_, name, since) = self.pending.remove(i);
                    // An agent that took its time was not left behind: it was waited for.
                    if AGENTS.contains(&name.as_str()) && at - since > 5_000 {
                        self.behind = self.behind.saturating_sub(1);
                    }
                }
                let text = said(content).trim();
                if text.starts_with("<task-notification>") {
                    // What it left running has ended, and it goes on with what it was asked.
                    self.behind = self.behind.saturating_sub(1);
                    self.ended = None;
                    self.asked.get_or_insert(at);
                } else if text.starts_with("[Request interrupted") {
                    self.drops();
                } else if prompt(&o).is_some() {
                    self.begins(at);
                }
            }
            "assistant" => {
                for b in blocks {
                    match str_of(b, "type") {
                        "text" => self.text = str_of(b, "text").trim().into(),
                        "tool_use" => {
                            let name = str_of(b, "name");
                            self.behind += u32::from(b["input"]["run_in_background"] == true || AGENTS.contains(&name));
                            self.pending.push((str_of(b, "id").into(), name.into(), at));
                            if let Some(q) = b["input"]["questions"][0]["question"].as_str() {
                                self.text = q.trim().into();
                            }
                        }
                        _ => {}
                    }
                }
                let stop = str_of(&o["message"], "stop_reason");
                self.ended = (!stop.is_empty() && stop != "tool_use" && stop != "pause_turn").then_some(at);
            }
            _ => {}
        }
    }

    fn codex(&mut self, line: &str) {
        // The rest carries the same again, and whole images.
        let head = line.get(..160).unwrap_or(line);
        if !["\"session_meta\"", "\"event_msg\"", "\"turn_context\""].iter().any(|k| head.contains(k)) {
            return;
        }
        let Ok(o) = serde_json::from_str::<Value>(line) else { return };
        let Some(at) = o["timestamp"].as_str().and_then(iso_to_ms) else { return };
        let p = &o["payload"];
        if !str_of(p, "cwd").is_empty() {
            self.cwd = str_of(p, "cwd").into();
        }
        match (str_of(&o, "type"), str_of(p, "type")) {
            // One launched by a command or by another agent.
            ("session_meta", _) => self.not_theirs |= p["source"] == "exec" || p["source"].is_object() || p["originator"] == "codex_exec",
            ("event_msg", "task_started") => self.begins(at),
            ("event_msg", "turn_aborted") => self.drops(),
            ("event_msg", "task_complete") => {
                if let Some(t) = p["last_agent_message"].as_str().filter(|t| !t.trim().is_empty()) {
                    self.text = t.trim().into();
                }
                self.ended = Some(at);
            }
            ("event_msg", "item_completed") if p["item"]["type"] == "AgentMessage" => {
                let text: Vec<&str> = p["item"]["content"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).collect();
                self.text = text.join("\n").trim().into();
            }
            _ => {}
        }
    }

    /// What there is to tell of it at `now`; nothing of before `from`.
    fn news(&mut self, now: i64, from: i64) -> Option<News> {
        let news = |what, t: &Turn| Some(News { who: t.who, what, cwd: t.cwd.clone(), text: t.text.clone() });
        let asked = self.asked?;
        if let Some(ended) = self.ended {
            if now - ended < if self.behind > 0 { HOLD } else { SETTLE } {
                return None;
            }
            let long = ended - asked >= LONG && ended >= from;
            let out = news(What::Ended, self);
            self.drops();
            return out.filter(|_| long && !self.not_theirs);
        }
        let (id, name, since) = self.pending.first()?.clone();
        let (what, after) = match name.as_str() {
            "AskUserQuestion" | "ExitPlanMode" => (What::Asks, ASKS_AFTER),
            "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => (What::Permit, STUCK_AFTER),
            // A command may just be taking long.
            _ => return None,
        };
        if now - since < after || self.told == id {
            return None;
        }
        self.told = id;
        news(what, self).filter(|_| since >= from && !self.not_theirs)
    }
}

pub struct Turns {
    /// Where the chat of the app works: that is not the user's.
    own: PathBuf,
    from: i64,
    list: HashMap<PathBuf, Turn>,
    next_look: Instant,
}

impl Turns {
    pub fn new(own: PathBuf) -> Turns {
        Turns { own, from: now_ms(), list: HashMap::new(), next_look: Instant::now() }
    }

    /// Reads what was written since the last time and says what is new.
    pub fn look(&mut self) -> Vec<News> {
        let now = now_ms();
        if Instant::now() >= self.next_look {
            self.next_look = Instant::now() + Duration::from_secs(10);
            self.find(now);
        }
        let mut out = Vec::new();
        for (file, t) in &mut self.list {
            let len = std::fs::metadata(file).map_or(0, |m| m.len());
            if len < t.offset {
                t.offset = 0; // written again from the start
            }
            if len > t.offset {
                let mut skip = std::mem::take(&mut t.skip_first);
                let from = t.offset;
                t.offset = read_new_lines(file, from, |l| {
                    if !std::mem::take(&mut skip) {
                        t.read(l);
                    }
                });
            }
            out.extend(t.news(now, self.from).filter(|n| !within(Path::new(&n.cwd), &self.own)));
        }
        out
    }

    /// Adds the conversations that are going on and forgets the ones that are not.
    fn find(&mut self, now: i64) {
        self.list.retain(|f, t| mtime_ms(f).is_some_and(|m| now - m < if t.asked.is_some() { FORGET } else { FRESH }));
        for (who, file, len) in recent(now) {
            let name = file.file_name().map(|n| n.to_os_string());
            // The folder of an account may be the same as the one of another.
            if !self.list.keys().any(|k| k.file_name() == name.as_deref()) {
                self.list.insert(file, Turn::new(who, len.saturating_sub(TAIL)));
            }
        }
    }
}

/// The conversations written to in the last minutes, with their size.
fn recent(now: i64) -> Vec<(Who, PathBuf, u64)> {
    let mut out = Vec::new();
    let mut add = |who, dir: &Path| {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = e.path();
            // On Windows the listing already has it: the file is not opened.
            let Some(m) = e.metadata().ok().filter(|m| m.is_file() && path.extension().is_some_and(|x| x == "jsonl")) else { continue };
            let at = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64);
            if now - at < FRESH {
                out.push((who, path, m.len()));
            }
        }
    };
    for root in std::iter::once(paths::get().claude_projects.clone()).chain(paths::in_profiles("claude/projects")) {
        for e in std::fs::read_dir(&root).into_iter().flatten().flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                add(Who::Claude, &e.path());
            }
        }
    }
    let today = chrono::Local::now();
    for root in std::iter::once(paths::get().codex_sessions[0].clone()).chain(paths::in_profiles("codex/sessions")) {
        for d in 0..3 {
            add(Who::Codex, &root.join((today - chrono::Duration::days(d)).format("%Y\\%m\\%d").to_string().replace('\\', std::path::MAIN_SEPARATOR_STR)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const T: i64 = 1_790_000_000_000;

    fn stamp(secs: i64) -> String {
        chrono::DateTime::from_timestamp_millis(T + secs * 1000).unwrap().to_rfc3339()
    }

    fn user(t: &mut Turn, secs: i64, text: &str) {
        t.read(&json!({"type":"user","timestamp":stamp(secs),"cwd":"C:\\p\\shop","entrypoint":"claude-vscode","message":{"role":"user","content":text}}).to_string());
    }

    fn says(t: &mut Turn, secs: i64, stop: &str, block: Value) {
        t.read(&json!({"type":"assistant","timestamp":stamp(secs),"cwd":"C:\\p\\shop","message":{"stop_reason":stop,"content":[block]}}).to_string());
    }

    fn tool(t: &mut Turn, secs: i64, id: &str, name: &str, input: Value) {
        says(t, secs, "tool_use", json!({"type":"tool_use","id":id,"name":name,"input":input}));
    }

    fn result(t: &mut Turn, secs: i64, id: &str) {
        t.read(&json!({"type":"user","timestamp":stamp(secs),"message":{"content":[{"type":"tool_result","tool_use_id":id,"content":"ok"}]}}).to_string());
    }

    fn at(t: &mut Turn, secs: i64) -> Option<What> {
        t.news(T + secs * 1000, T).map(|n| n.what)
    }

    #[test]
    fn a_long_turn_is_told_once() {
        let mut t = Turn::new(Who::Claude, 0);
        user(&mut t, 0, "fix the till");
        tool(&mut t, 5, "a", "Bash", json!({"command":"npm test"}));
        assert_eq!(at(&mut t, 600), None, "a command may take long");
        result(&mut t, 90, "a");
        says(&mut t, 100, "end_turn", json!({"type":"text","text":"It is fixed."}));
        assert_eq!(at(&mut t, 101), None, "it may go on");
        let n = t.news(T + 110_000, T).unwrap();
        assert_eq!((n.what, n.cwd.as_str(), n.text.as_str()), (What::Ended, "C:\\p\\shop", "It is fixed."));
        assert_eq!(at(&mut t, 200), None);
        // A short one, one the user stops and one of before.
        user(&mut t, 300, "thanks");
        says(&mut t, 310, "end_turn", json!({"type":"text","text":"You are welcome."}));
        assert_eq!(at(&mut t, 330), None);
        user(&mut t, 400, "now the web");
        user(&mut t, 500, "[Request interrupted by user]");
        assert_eq!(at(&mut t, 900), None);
        let mut old = Turn::new(Who::Claude, 0);
        user(&mut old, -900, "x");
        says(&mut old, -100, "end_turn", json!({"type":"text","text":"y"}));
        assert_eq!(at(&mut old, 10), None, "it was before the app started");
    }

    #[test]
    fn what_was_left_running_is_waited_for() {
        let mut t = Turn::new(Who::Claude, 0);
        user(&mut t, 0, "build it");
        tool(&mut t, 5, "a", "Bash", json!({"command":"build","run_in_background":true}));
        result(&mut t, 6, "a");
        says(&mut t, 70, "end_turn", json!({"type":"text","text":"Building."}));
        assert_eq!(at(&mut t, 100), None);
        user(&mut t, 130, "<task-notification>\n<status>completed</status></task-notification>");
        says(&mut t, 140, "end_turn", json!({"type":"text","text":"Built."}));
        assert_eq!(t.news(T + 150_000, T).map(|n| n.text).as_deref(), Some("Built."));
        // A server that never ends does not silence it for ever.
        user(&mut t, 200, "start the server");
        tool(&mut t, 205, "b", "Bash", json!({"run_in_background":true}));
        result(&mut t, 206, "b");
        says(&mut t, 270, "end_turn", json!({"type":"text","text":"It is on."}));
        assert_eq!((at(&mut t, 300), at(&mut t, 460)), (None, Some(What::Ended)));
    }

    #[test]
    fn it_waits_for_the_user() {
        let mut t = Turn::new(Who::Claude, 0);
        user(&mut t, 0, "plan it");
        tool(&mut t, 5, "a", "AskUserQuestion", json!({"questions":[{"question":"In which color?"}]}));
        assert_eq!(at(&mut t, 6), None);
        assert_eq!(t.news(T + 12_000, T).map(|n| (n.what, n.text)), Some((What::Asks, "In which color?".into())));
        assert_eq!(at(&mut t, 60), None);
        result(&mut t, 70, "a");
        tool(&mut t, 71, "b", "Edit", json!({"file_path":"a"}));
        assert_eq!((at(&mut t, 80), at(&mut t, 115), at(&mut t, 200)), (None, Some(What::Permit), None));
        // Of a program, nothing.
        let mut p = Turn::new(Who::Claude, 0);
        p.read(&json!({"type":"user","timestamp":stamp(0),"entrypoint":"sdk-cli","message":{"content":"x"}}).to_string());
        says(&mut p, 100, "end_turn", json!({"type":"text","text":"y"}));
        assert_eq!(at(&mut p, 200), None);
    }

    #[test]
    fn codex_turns() {
        // As Codex writes it: what a line is goes first.
        let line = |secs: i64, kind: &str, payload: Value| format!(r#"{{"timestamp":"{}","type":"{kind}","payload":{payload}}}"#, stamp(secs));
        let mut t = Turn::new(Who::Codex, 0);
        t.read(&line(0, "session_meta", json!({"cwd":"C:\\p\\web","source":"vscode"})));
        t.read(&line(1, "event_msg", json!({"type":"task_started"})));
        t.read(&line(50, "event_msg", json!({"type":"item_completed","item":{"type":"AgentMessage","content":[{"type":"Text","text":"Done."}]}})));
        t.read(&line(90, "event_msg", json!({"type":"task_complete"})));
        assert_eq!(t.news(T + 100_000, T), Some(News { who: Who::Codex, what: What::Ended, cwd: "C:\\p\\web".into(), text: "Done.".into() }));
        t.read(&line(200, "event_msg", json!({"type":"task_started"})));
        t.read(&line(290, "event_msg", json!({"type":"turn_aborted"})));
        assert_eq!(at(&mut t, 400), None);
        let mut t = Turn::new(Who::Codex, 0);
        t.read(&line(0, "session_meta", json!({"cwd":"C:\\p\\web","source":"exec"})));
        t.read(&line(1, "event_msg", json!({"type":"task_started"})));
        t.read(&line(90, "event_msg", json!({"type":"task_complete","last_agent_message":"x"})));
        assert_eq!(at(&mut t, 100), None, "another agent launched it");
    }
}
