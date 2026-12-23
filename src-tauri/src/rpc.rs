//! Codex and Antigravity when they may do things. Run for one question they cannot ask anything
//! back, so they are run as the servers their editors use: `codex app-server` and `agy acp` (the
//! Agent Client Protocol). Both talk JSON-RPC, one message per line.
//!
//! `Talk` only turns lines into what happens and what to send back: cli.rs has the process.
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;

use serde_json::{json, Value};

use crate::cli::{agy_counts, inner_command, step, Ask, ChatAgent, Ev, StepKind, EFFORT};
use crate::i18n::tr;
use crate::permit::{self, ChatMode, Permit, PermitKind};
use crate::usage::{codex_counts, Counts};
use crate::util::str_at;

/// Changes on their way.
struct Change {
    files: Vec<PathBuf>,
    what: String,
    /// Some file goes away.
    gone: bool,
}

pub struct Talk {
    agent: ChatAgent,
    mode: ChatMode,
    /// Where it runs, which says nothing to the user, and the folders of the projects.
    dir: PathBuf,
    roots: Vec<PathBuf>,
    /// What is left to send: each one goes after the answer to the one before.
    next: VecDeque<(&'static str, Value)>,
    sent: i64,
    /// Its name for this conversation.
    session: String,
    /// What it has said since it last did something: it explains the next change.
    said: String,
    /// The message being written is a comment on the way.
    comment: bool,
    /// Antigravity: the message the last text belongs to.
    message: String,
    /// Codex: the changes on their way, by their id. It asks about them without saying them again.
    changes: HashMap<String, Change>,
    /// Antigravity: what it has asked about.
    asked: Vec<String>,
    /// Antigravity: the user said no, and it has said nothing since.
    refused: bool,
    /// Antigravity: what it spent before it was given the word again.
    spent: Counts,
}

fn text<'a>(v: &'a Value, path: &[&str]) -> &'a str {
    str_at(v, path).unwrap_or("")
}

impl Talk {
    /// The conversation and the first thing to send.
    pub fn new(a: &Ask) -> (Talk, Value) {
        let dir = a.place.dir.display().to_string();
        let model = (!a.model.is_empty()).then_some(a.model);
        let next: Vec<(&'static str, Value)> = if a.agent == ChatAgent::Codex {
            let auto = a.mode == ChatMode::Auto;
            let (sandbox, reviewer) = if auto { ("workspace-write", "auto_review") } else { ("read-only", "user") };
            let thread = json!({ "cwd": dir, "model": model, "sandbox": sandbox, "approvalPolicy": "on-request", "approvalsReviewer": reviewer, "ephemeral": true, "developerInstructions": a.system });
            let mut input = vec![json!({ "type": "text", "text": a.input, "text_elements": [] })];
            input.extend(a.images.iter().map(|i| json!({ "type": "localImage", "path": i })));
            let mut turn = json!({ "effort": EFFORT, "input": input });
            if auto {
                turn["sandboxPolicy"] =
                    json!({ "type": "workspaceWrite", "writableRoots": a.place.extra, "networkAccess": false, "excludeTmpdirEnvVar": false, "excludeSlashTmp": false });
            }
            let client = json!({ "name": "vertice", "title": "Vértice", "version": env!("CARGO_PKG_VERSION") });
            vec![("initialize", json!({ "clientInfo": client, "capabilities": null })), ("thread/start", thread), ("turn/start", turn)]
        } else {
            let mode = match a.mode {
                ChatMode::Read => "plan",
                // The changes that need no answer are allowed here: see `agy_permit`.
                ChatMode::Ask | ChatMode::Edits => "default",
                ChatMode::Auto => "auto",
            };
            let client = json!({ "name": "vertice", "title": "Vértice", "version": env!("CARGO_PKG_VERSION") });
            let can = json!({ "fs": { "readTextFile": false, "writeTextFile": false }, "terminal": false });
            vec![
                ("initialize", json!({ "protocolVersion": 1, "clientCapabilities": can, "clientInfo": client })),
                ("session/new", json!({ "cwd": dir, "mcpServers": [], "additionalDirectories": a.place.extra })),
                ("session/set_mode", json!({ "modeId": mode })),
                match model {
                    Some(m) => ("session/set_model", json!({ "modelId": m })),
                    None => ("session/set_config_option", json!({ "configId": "thought_level", "value": EFFORT })),
                },
                // It has no option for instructions: they go before the question.
                ("session/prompt", json!({ "prompt": [{ "type": "text", "text": format!("{}\n\n{}", a.system, a.input) }] })),
            ]
        };
        let mut talk = Talk {
            agent: a.agent,
            mode: a.mode,
            dir: a.place.dir.clone(),
            roots: a.place.extra.clone(),
            next: next.into(),
            sent: 0,
            session: String::new(),
            said: String::new(),
            comment: false,
            message: String::new(),
            changes: HashMap::new(),
            asked: Vec::new(),
            refused: false,
            spent: Counts::default(),
        };
        let first = talk.send_next().expect("there is something to send");
        (talk, first)
    }

    fn codex(&self) -> bool {
        self.agent == ChatAgent::Codex
    }

    /// Codex leaves the version of the protocol out.
    fn wrap(&self, mut v: Value) -> Value {
        if !self.codex() {
            v["jsonrpc"] = json!("2.0");
        }
        v
    }

    fn send_next(&mut self) -> Option<Value> {
        let (method, mut params) = self.next.pop_front()?;
        if !self.session.is_empty() {
            params[if self.codex() { "threadId" } else { "sessionId" }] = json!(self.session);
        }
        self.sent += 1;
        Some(self.wrap(json!({ "id": self.sent, "method": method, "params": params })))
    }

    pub fn line(&mut self, v: &Value) -> Vec<Ev> {
        match (v["method"].as_str(), v["id"].is_null()) {
            (None, _) => self.answered(v),
            (Some(m), false) => vec![self.asks(m, v)],
            (Some(m), true) if self.codex() => self.codex_tells(m, &v["params"]),
            (Some(m), true) => self.agy_tells(m, &v["params"]["update"]),
        }
    }

    /// The answer to the last thing sent.
    fn answered(&mut self, v: &Value) -> Vec<Ev> {
        if v["error"].is_object() {
            return vec![Ev::Fail(text(v, &["error", "message"]).into())];
        }
        let r = &v["result"];
        if let Some(id) = str_at(r, &["thread", "id"]).or_else(|| r["sessionId"].as_str()) {
            self.session = id.into();
        }
        let mut out = Vec::new();
        if self.codex() && self.sent == 1 {
            out.push(Ev::Send(json!({ "method": "initialized" })));
        }
        match self.send_next() {
            Some(next) => out.push(Ev::Send(next)),
            // Codex answers this when it begins; Antigravity, when it ends.
            None if self.codex() => {}
            None => {
                let used = self.agy_used(&r["usage"]);
                if std::mem::take(&mut self.refused) {
                    // It stops at a no, without going on with the rest or telling what was left.
                    self.spent = used;
                    self.next.push_back(("session/prompt", json!({ "prompt": [{ "type": "text", "text": permit::DENIED }] })));
                    out.extend(self.send_next().map(Ev::Send));
                } else {
                    out.extend([Ev::Used(used), Ev::Done(String::new())]);
                }
            }
        }
        out
    }

    /// The user said no to the last thing it asked for. What it had said was about that.
    pub fn refused(&mut self) {
        self.said.clear();
        self.refused = !self.codex();
    }

    // ---------- what it asks ----------

    fn asks(&mut self, method: &str, v: &Value) -> Ev {
        let p = &v["params"];
        let permit = match method {
            "item/commandExecution/requestApproval" => Some(self.codex_command(v, p)),
            "item/fileChange/requestApproval" => self.codex_change(v, p),
            "session/request_permission" => self.agy_permit(v, p),
            _ => None,
        };
        match permit {
            Some(p) => p,
            // Something this window has no way to show: it must not wait for ever.
            None => Ev::Send(self.wrap(json!({ "id": v["id"], "error": { "code": -32601, "message": "not supported" } }))),
        }
    }

    fn codex_command(&self, v: &Value, p: &Value) -> Ev {
        let reply = |d: &str| json!({ "id": v["id"], "result": { "decision": d } });
        let what = match p["command"].as_str() {
            Some(c) => inner_command(c),
            None => permit::pretty(&p["networkApprovalContext"]),
        };
        let at = p["cwd"].as_str().filter(|d| !d.eq_ignore_ascii_case(&self.dir.to_string_lossy())).unwrap_or("");
        let why = p["reason"].as_str().filter(|r| !r.trim().is_empty()).unwrap_or(&self.said);
        Ev::Permit(Permit::new(PermitKind::Run, why, at, what, reply("accept"), reply("decline")))
    }

    fn codex_change(&self, v: &Value, p: &Value) -> Option<Ev> {
        let reply = |d: &str| json!({ "id": v["id"], "result": { "decision": d } });
        let Change { files, what, gone } = self.changes.get(p["itemId"].as_str()?)?;
        if self.mode == ChatMode::Edits && !gone && permit::plain(files, &self.roots) {
            return Some(Ev::Send(reply("accept")));
        }
        let place = files.iter().map(|f| f.display().to_string()).collect::<Vec<_>>().join("\n");
        let why = p["reason"].as_str().filter(|r| !r.trim().is_empty()).unwrap_or(&self.said);
        Some(Ev::Permit(Permit::new(PermitKind::Change, why, &place, what.clone(), reply("accept"), reply("decline"))))
    }

    fn agy_permit(&mut self, v: &Value, p: &Value) -> Option<Ev> {
        let option = |kind: &str| p["options"].as_array()?.iter().find(|o| o["kind"] == kind)?["optionId"].as_str();
        let reply = |outcome: Value| json!({ "jsonrpc": "2.0", "id": v["id"], "result": { "outcome": outcome } });
        let chosen = |id: &str| reply(json!({ "outcome": "selected", "optionId": id }));
        let yes = chosen(option("allow_once")?);
        let no = option("reject_once").map_or_else(|| reply(json!({ "outcome": "cancelled" })), chosen);
        let c = &p["toolCall"];
        self.asked.push(text(c, &["toolCallId"]).into());
        let input = &c["rawInput"];
        let diffs: Vec<&Value> = c["content"].as_array().into_iter().flatten().filter(|d| d["type"] == "diff").collect();
        let places: Vec<&str> = c["locations"].as_array().into_iter().flatten().filter_map(|l| l["path"].as_str()).collect();
        let at = places.first().copied().or(input["Path"].as_str()).unwrap_or("");
        let kind = text(c, &["kind"]);
        if self.mode == ChatMode::Edits && kind == "edit" && permit::plain(&places.iter().map(PathBuf::from).collect::<Vec<_>>(), &self.roots) {
            return Some(Ev::Send(yes));
        }
        Some(Ev::Permit(match kind {
            "execute" => {
                let what = input["CommandLine"].as_str().or(c["title"].as_str()).unwrap_or("").to_string();
                let why = input["toolSummary"].as_str().unwrap_or(&self.said);
                Permit::new(PermitKind::Run, why, text(input, &["Cwd"]), what, yes, no)
            }
            "edit" | "delete" | "move" => {
                let what = diffs.iter().map(|d| permit::diff(text(d, &["oldText"]), text(d, &["newText"]))).collect::<Vec<_>>().join("\n");
                Permit::new(PermitKind::Change, &self.said, at, if what.is_empty() { permit::pretty(input) } else { what }, yes, no)
            }
            "read" | "search" => Permit::new(PermitKind::Read, &self.said, at, permit::pretty(input), yes, no),
            _ => Permit::new(PermitKind::Other, &self.said, text(c, &["name"]), format!("{}\n{}", text(c, &["title"]), permit::pretty(input)), yes, no),
        }))
    }

    // ---------- what it tells ----------

    fn codex_tells(&mut self, method: &str, p: &Value) -> Vec<Ev> {
        // An agent it has started has its own conversation.
        if p["threadId"].as_str().is_some_and(|t| t != self.session) {
            return Vec::new();
        }
        let item = &p["item"];
        let mut out = Vec::new();
        match (method, item["type"].as_str()) {
            ("item/started", Some("agentMessage")) => {
                self.comment = item["phase"] == "commentary";
                if !self.comment {
                    out.push(Ev::Fresh);
                }
            }
            ("item/agentMessage/delta", _) if !self.comment => out.extend(p["delta"].as_str().map(|t| Ev::Text(t.into()))),
            ("item/completed", Some("agentMessage")) => {
                let said = text(item, &["text"]);
                self.said = said.into();
                if item["phase"] == "commentary" {
                    out.push(step(StepKind::Note, said));
                } else {
                    out.extend([Ev::Fresh, Ev::Text(said.into())]);
                }
            }
            ("item/started", Some("commandExecution")) => out.push(step(StepKind::Run, &inner_command(text(item, &["command"])))),
            ("item/started", Some("fileChange")) => {
                let all: Vec<&Value> = item["changes"].as_array().into_iter().flatten().collect();
                let files: Vec<PathBuf> = all.iter().flat_map(|c| [c["path"].as_str(), str_at(c, &["kind", "move_path"])]).flatten().map(PathBuf::from).collect();
                out.extend(files.first().map(|f| step(StepKind::Change, &f.display().to_string())));
                let what = all.iter().map(|c| codex_diff(c, all.len() > 1)).collect::<Vec<_>>().join("\n");
                let gone = all.iter().any(|c| c["kind"]["type"] == "delete");
                self.changes.insert(text(item, &["id"]).into(), Change { files, what: permit::short(&what), gone });
            }
            ("item/completed", Some("commandExecution" | "fileChange")) => self.said.clear(),
            ("item/started" | "item/completed", Some("webSearch")) => out.push(step(StepKind::Web, text(item, &["query"]))),
            ("thread/tokenUsage/updated", _) => {
                let u = &p["tokenUsage"]["total"];
                let all = json!({ "input_tokens": u["inputTokens"], "cached_input_tokens": u["cachedInputTokens"], "cache_write_input_tokens": u["cacheWriteInputTokens"], "output_tokens": u["outputTokens"] });
                out.push(Ev::Used(codex_counts(&all)));
            }
            ("turn/completed", _) => out.push(match text(p, &["turn", "status"]) {
                "completed" => Ev::Done(String::new()),
                status => Ev::Fail(str_at(p, &["turn", "error", "message"]).unwrap_or(status).into()),
            }),
            // Also sent while it reconnects.
            ("error", _) => out.extend(str_at(p, &["error", "message"]).map(|m| Ev::Warn(m.into()))),
            _ => {}
        }
        out
    }

    /// Its own counts, with the names it gives them elsewhere.
    fn agy_used(&self, u: &Value) -> Counts {
        let mut all = agy_counts(&json!({
            "input_tokens": u["inputTokens"], "output_tokens": u["outputTokens"], "thinking_tokens": u["thoughtTokens"],
            "cache_read_tokens": u["cachedReadTokens"], "total_tokens": u["totalTokens"],
        }));
        all.plus(&self.spent);
        all
    }

    fn agy_tells(&mut self, method: &str, u: &Value) -> Vec<Ev> {
        if method != "session/update" {
            return Vec::new();
        }
        let mut out = Vec::new();
        let kind = text(u, &["kind"]);
        let input = &u["rawInput"];
        match text(u, &["sessionUpdate"]) {
            "agent_message_chunk" => {
                let id = text(u, &["messageId"]);
                if self.message != id {
                    self.message = id.into();
                    self.said.clear();
                    out.push(Ev::Fresh);
                }
                let t = text(u, &["content", "text"]);
                self.said += t;
                self.refused = false;
                out.push(Ev::Text(t.into()));
            }
            "tool_call" => {
                let path = u["locations"][0]["path"].as_str().unwrap_or("");
                out.push(match kind {
                    "read" => step(StepKind::Read, path),
                    "edit" | "delete" | "move" => step(StepKind::Change, path),
                    "search" => step(StepKind::Search, input["Query"].as_str().or(input["Pattern"].as_str()).unwrap_or("")),
                    "execute" => step(StepKind::Run, input["toolSummary"].as_str().unwrap_or_else(|| text(u, &["title"]))),
                    "fetch" => step(StepKind::Web, text(u, &["title"])),
                    _ => step(StepKind::Other, text(u, &["title"])),
                });
            }
            "tool_call_update" if u["status"] == "completed" => {
                self.said.clear();
                let held = self.mode != ChatMode::Auto && ["execute", "edit", "delete", "move"].contains(&kind);
                if held && !self.asked.iter().any(|a| a == text(u, &["toolCallId"])) {
                    let why = tr("Antigravity did this without asking, so it was stopped", "Antigravity hizo esto sin preguntar, así que se detuvo");
                    out.push(Ev::Fail(format!("{why}: {}", text(u, &["title"]))));
                }
            }
            "usage_update" => {
                let turn = &u["_meta"]["antigravity"]["turnUsage"];
                if turn.is_object() {
                    out.push(Ev::Used(self.agy_used(turn)));
                }
            }
            _ => {}
        }
        out
    }
}

/// A change of Codex. A new file comes with its text, and one that goes, with the one it had.
fn codex_diff(c: &Value, name: bool) -> String {
    let (kind, d) = (text(c, &["kind", "type"]), text(c, &["diff"]));
    let body = match kind {
        "add" => permit::diff("", d),
        "delete" => permit::diff(d, ""),
        _ => d.trim_end().to_string(),
    };
    let (path, to) = (text(c, &["path"]), text(c, &["kind", "move_path"]));
    let head = match kind {
        "delete" => format!("{} {path}\n", tr("Deletes", "Borra")),
        _ if !to.is_empty() => format!("{path} → {to}\n"),
        _ if name => format!("{path}\n"),
        _ => String::new(),
    };
    head + &body
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::Place;

    fn talk(agent: ChatAgent, mode: ChatMode, model: &str) -> (Talk, Value) {
        let place = Place { dir: r"C:\own".into(), extra: vec![r"C:\shop".into()], vars: Vec::new() };
        Talk::new(&Ask { agent, place: &place, model, system: "Be brief", input: "--yolo clean it", images: &[r"C:\i\a.png".into()], tools: true, mode })
    }

    fn sent(evs: Vec<Ev>) -> Vec<Value> {
        evs.into_iter().filter_map(|e| if let Ev::Send(v) = e { Some(v) } else { None }).collect()
    }

    fn permit(evs: Vec<Ev>) -> Permit {
        match evs.into_iter().next() {
            Some(Ev::Permit(p)) => p,
            other => panic!("{other:?}"),
        }
    }

    /// Up to the question, with what was sent on the way.
    fn begin(agent: ChatAgent, mode: ChatMode, model: &str) -> (Talk, Vec<Value>) {
        let (mut t, first) = talk(agent, mode, model);
        let mut all = vec![first];
        let answers = [json!({}), if agent == ChatAgent::Codex { json!({ "thread": { "id": "t1" } }) } else { json!({ "sessionId": "t1" }) }, json!({}), json!({})];
        for r in answers.into_iter().take(if agent == ChatAgent::Codex { 2 } else { 4 }) {
            let id = all.last().unwrap()["id"].clone();
            all.extend(sent(t.line(&json!({ "id": id, "result": r }))));
        }
        (t, all)
    }

    #[test]
    fn codex_can_only_write_what_the_user_allows() {
        for mode in [ChatMode::Ask, ChatMode::Edits] {
            let (_, all) = begin(ChatAgent::Codex, mode, "gpt-6");
            assert_eq!(all.iter().map(|v| v["method"].as_str().unwrap()).collect::<Vec<_>>(), ["initialize", "initialized", "thread/start", "turn/start"]);
            let t = &all[2]["params"];
            assert_eq!((&t["sandbox"], &t["approvalPolicy"], &t["approvalsReviewer"], &t["ephemeral"]), (&json!("read-only"), &json!("on-request"), &json!("user"), &json!(true)));
            assert_eq!((&t["model"], &t["developerInstructions"], &t["cwd"]), (&json!("gpt-6"), &json!("Be brief"), &json!(r"C:\own")));
            let turn = &all[3]["params"];
            assert_eq!((&turn["threadId"], &turn["input"][0]["text"], &turn["input"][1]["path"]), (&json!("t1"), &json!("--yolo clean it"), &json!(r"C:\i\a.png")));
            assert!(turn["sandboxPolicy"].is_null());
        }
        let (_, all) = begin(ChatAgent::Codex, ChatMode::Auto, "");
        assert_eq!((&all[2]["params"]["approvalsReviewer"], &all[2]["params"]["model"]), (&json!("auto_review"), &Value::Null));
        let policy = &all[3]["params"]["sandboxPolicy"];
        assert_eq!((&policy["writableRoots"], &policy["networkAccess"]), (&json!([r"C:\shop"]), &json!(false)));
    }

    #[test]
    fn codex_asks_with_its_reason_and_the_command_as_it_is() {
        let (mut t, _) = begin(ChatAgent::Codex, ChatMode::Ask, "");
        let ask = |id: i64, reason: Value| {
            json!({ "method": "item/commandExecution/requestApproval", "id": id, "params": { "threadId": "t1", "itemId": "x", "cwd": r"C:\own", "reason": reason,
                "command": r#""C:\\W\\powershell.exe" -Command 'Remove-Item '"'dist' -Recurse""# } })
        };
        let p = permit(t.line(&ask(0, json!("Deletes the compiled files"))));
        assert_eq!(
            (p.shown.kind, p.shown.why.as_str(), p.shown.place.as_str(), p.shown.what.as_str()),
            (PermitKind::Run, "Deletes the compiled files", "", "Remove-Item 'dist' -Recurse")
        );
        assert_eq!((p.yes, p.no), (json!({ "id": 0, "result": { "decision": "accept" } }), json!({ "id": 0, "result": { "decision": "decline" } })));
        // Without a reason, what it has just said.
        t.line(&json!({ "method": "item/completed", "params": { "threadId": "t1", "item": { "type": "agentMessage", "text": "I will clean it.", "phase": "commentary" } } }));
        assert_eq!(permit(t.line(&ask(1, Value::Null))).shown.why, "I will clean it.");
        // What cannot be shown is refused, not left waiting.
        let no = sent(t.line(&json!({ "method": "mcpServer/elicitation/request", "id": 5, "params": {} })));
        assert_eq!((&no[0]["id"], &no[0]["error"]["code"]), (&json!(5), &json!(-32601)));
    }

    #[test]
    fn codex_changes_ordinary_files_alone_only_when_it_was_accepted() {
        let change = |t: &mut Talk, path: &str| {
            t.line(&json!({ "method": "item/started", "params": { "threadId": "t1", "item": { "type": "fileChange", "id": "c1",
                "changes": [{ "path": path, "kind": { "type": "update", "move_path": null }, "diff": "@@ -1 +1 @@\n-a\n+b\n" }] } } }));
            t.line(&json!({ "method": "item/fileChange/requestApproval", "id": 3, "params": { "threadId": "t1", "itemId": "c1", "reason": null } }))
        };
        let (mut t, _) = begin(ChatAgent::Codex, ChatMode::Ask, "");
        let p = permit(change(&mut t, r"C:\shop\a.ts"));
        assert_eq!((p.shown.kind, p.shown.place.as_str(), p.shown.what.as_str()), (PermitKind::Change, r"C:\shop\a.ts", "@@ -1 +1 @@\n-a\n+b"));
        let (mut t, _) = begin(ChatAgent::Codex, ChatMode::Edits, "");
        assert_eq!(sent(change(&mut t, r"C:\shop\a.ts")), [json!({ "id": 3, "result": { "decision": "accept" } })]);
        assert_eq!(permit(change(&mut t, r"C:\shop\.git\config")).shown.kind, PermitKind::Change);
        assert_eq!(permit(change(&mut t, r"C:\other\a.ts")).shown.kind, PermitKind::Change);
        // A file that goes away is always asked about.
        let gone = json!({ "path": r"C:\shop\a.ts", "kind": { "type": "delete" }, "diff": "x\n" });
        t.line(&json!({ "method": "item/started", "params": { "threadId": "t1", "item": { "type": "fileChange", "id": "c2", "changes": [gone] } } }));
        assert_eq!(permit(t.line(&json!({ "method": "item/fileChange/requestApproval", "id": 4, "params": { "threadId": "t1", "itemId": "c2" } }))).shown.kind, PermitKind::Change);
        let gone = json!({ "path": "a", "kind": { "type": "delete" }, "diff": "x\ny\n" });
        assert!(codex_diff(&gone, false).ends_with(" a\n- x\n- y") && codex_diff(&json!({ "path": "a", "kind": { "type": "add" }, "diff": "x\n" }), true) == "a\n+ x");
    }

    #[test]
    fn what_codex_says_and_spends() {
        let (mut t, _) = begin(ChatAgent::Codex, ChatMode::Ask, "");
        let mut tell = |method: &str, p: Value| t.line(&json!({ "method": method, "params": p }));
        let msg = |phase: &str, text: &str| json!({ "threadId": "t1", "item": { "type": "agentMessage", "phase": phase, "text": text } });
        assert!(tell("item/started", msg("commentary", "")).is_empty());
        assert!(tell("item/agentMessage/delta", json!({ "threadId": "t1", "delta": "I " })).is_empty());
        assert_eq!(tell("item/completed", msg("commentary", "I will look.")), [step(StepKind::Note, "I will look.")]);
        assert_eq!(tell("item/started", msg("final_answer", "")), [Ev::Fresh]);
        assert_eq!(tell("item/agentMessage/delta", json!({ "threadId": "t1", "delta": "Do" })), [Ev::Text("Do".into())]);
        assert_eq!(tell("item/completed", msg("final_answer", "Done.")), [Ev::Fresh, Ev::Text("Done.".into())]);
        let used = tell("thread/tokenUsage/updated", json!({ "threadId": "t1", "tokenUsage": { "total": { "inputTokens": 100, "cachedInputTokens": 60, "outputTokens": 7 } } }));
        assert!(matches!(&used[..], [Ev::Used(c)] if (c.input, c.cr, c.out) == (40, 60, 7)));
        // An agent of its own that ends does not end the answer.
        assert!(tell("turn/completed", json!({ "threadId": "t2", "turn": { "status": "completed" } })).is_empty());
        assert_eq!(tell("turn/completed", json!({ "threadId": "t1", "turn": { "status": "failed", "error": { "message": "limit" } } })), [Ev::Fail("limit".into())]);
        assert_eq!(tell("turn/completed", json!({ "threadId": "t1", "turn": { "status": "completed" } })), [Ev::Done(String::new())]);
        assert_eq!(t.line(&json!({ "id": 3, "error": { "message": "no" } })), [Ev::Fail("no".into())]);
    }

    #[test]
    fn antigravity_is_asked_in_the_mode_chosen() {
        for (mode, name) in [(ChatMode::Ask, "default"), (ChatMode::Edits, "default"), (ChatMode::Auto, "auto")] {
            let (mut t, all) = begin(ChatAgent::Gemini, mode, "gemini-4-low");
            assert_eq!(
                all.iter().map(|v| v["method"].as_str().unwrap()).collect::<Vec<_>>(),
                ["initialize", "session/new", "session/set_mode", "session/set_model", "session/prompt"]
            );
            assert_eq!((&all[2]["params"]["modeId"], &all[2]["params"]["sessionId"], &all[2]["jsonrpc"]), (&json!(name), &json!("t1"), &json!("2.0")));
            assert_eq!(all[4]["params"]["prompt"][0]["text"], "Be brief\n\n--yolo clean it");
            let end =
                t.line(&json!({ "id": 5, "result": { "stopReason": "end_turn", "usage": { "inputTokens": 10, "outputTokens": 3, "cachedReadTokens": 5, "totalTokens": 18 } } }));
            assert!(matches!(&end[..], [Ev::Used(c), Ev::Done(_)] if (c.input, c.out, c.cr) == (10, 3, 5)));
        }
        let (_, all) = begin(ChatAgent::Gemini, ChatMode::Ask, "");
        assert_eq!((&all[3]["method"], &all[3]["params"]["value"]), (&json!("session/set_config_option"), &json!(EFFORT)));
    }

    #[test]
    fn antigravity_explains_a_command_and_cannot_do_it_without_asking() {
        let call = |id: &str, status: &str| {
            json!({ "sessionUpdate": "tool_call_update", "toolCallId": id, "status": status, "kind": "execute", "title": "rm dist", "name": "run_command",
                "rawInput": { "CommandLine": "rm dist", "toolSummary": "Deletes the compiled files" } })
        };
        let options = json!([{ "optionId": "a", "kind": "allow_once" }, { "optionId": "d", "kind": "reject_once" }]);
        let ask = |c: Value, o: &Value| json!({ "jsonrpc": "2.0", "id": "1", "method": "session/request_permission", "params": { "toolCall": c, "options": o } });
        let update = |u: Value| json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "update": u } });
        let (mut t, _) = begin(ChatAgent::Gemini, ChatMode::Ask, "");
        let p = permit(t.line(&ask(call("c1", "pending"), &options)));
        assert_eq!((p.shown.kind, p.shown.why.as_str(), p.shown.what.as_str()), (PermitKind::Run, "Deletes the compiled files", "rm dist"));
        assert_eq!((&p.yes["result"]["outcome"]["optionId"], &p.no["result"]["outcome"]["optionId"]), (&json!("a"), &json!("d")));
        assert!(t.line(&update(call("c1", "completed"))).is_empty());
        assert!(matches!(&t.line(&update(call("c2", "completed")))[..], [Ev::Fail(e)] if e.ends_with(": rm dist")));
        let edit = json!({ "toolCallId": "c3", "kind": "edit", "name": "edit_file", "locations": [{ "path": r"C:\shop\a.txt" }], "content": [{ "type": "diff", "path": "x", "oldText": "a", "newText": "b" }] });
        let p = permit(t.line(&ask(edit.clone(), &options)));
        assert_eq!((p.shown.kind, p.shown.place.as_str(), p.shown.what.as_str()), (PermitKind::Change, r"C:\shop\a.txt", "- a\n+ b"));
        // Nothing to allow it with: it is refused.
        assert_eq!(sent(t.line(&ask(edit.clone(), &json!([]))))[0]["error"]["code"], -32601);
        let p = permit(t.line(&ask(json!({ "toolCallId": "c4", "kind": "read", "name": "read_file", "rawInput": { "Path": r"C:\shop\.env" } }), &options)));
        assert_eq!((p.shown.kind, p.shown.place.as_str()), (PermitKind::Read, r"C:\shop\.env"));
        // It stops at a no: it is given the word again, once, and what it spends is added up.
        t.refused();
        let end = json!({ "id": 5, "result": { "stopReason": "end_turn", "usage": { "inputTokens": 10, "outputTokens": 3, "cachedReadTokens": 0, "totalTokens": 13 } } });
        let again = sent(t.line(&end));
        assert_eq!((&again[0]["method"], &again[0]["params"]["prompt"][0]["text"], again.len()), (&json!("session/prompt"), &json!(permit::DENIED), 1));
        assert!(matches!(&t.line(&end)[..], [Ev::Used(c), Ev::Done(_)] if (c.input, c.out) == (20, 6)));
        // Accepting edits: the ordinary files of the projects, and nothing else.
        let (mut t, _) = begin(ChatAgent::Gemini, ChatMode::Edits, "");
        assert_eq!(sent(t.line(&ask(edit.clone(), &options)))[0]["result"]["outcome"]["optionId"], "a");
        let mut env = edit.clone();
        env["locations"][0]["path"] = json!(r"C:\shop\.env");
        assert_eq!(permit(t.line(&ask(env, &options))).shown.kind, PermitKind::Change);
        let mut gone = edit;
        gone["kind"] = json!("delete");
        assert_eq!(permit(t.line(&ask(gone, &options))).shown.kind, PermitKind::Change);
        // What was accepted beforehand, or left to its judgement, does not stop it.
        let (mut t, _) = begin(ChatAgent::Gemini, ChatMode::Auto, "");
        assert!(t.line(&update(call("c2", "completed"))).is_empty());
        let chunk = |id: &str, t: &str| update(json!({ "sessionUpdate": "agent_message_chunk", "messageId": id, "content": { "type": "text", "text": t } }));
        // Each message takes the place of the one before.
        assert_eq!(["s1", "s1", "s2"].map(|id| t.line(&chunk(id, "a")).len()), [2, 1, 2]);
    }
}
