//! What an agent may do from the chat, and how the user is asked before it does it.
//!
//! Each tool asks in its own way (cli.rs, rpc.rs). Here it becomes the same thing for all of them:
//! what it is for, in words, and the command or the change as it is, which the user can also see.
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::cli::{clip, ChatAgent};
use crate::folders::within;
use crate::util::{write_atomic, Result};

/// The longest change that is shown. A command is always whole.
const CHANGE_MAX: usize = 40_000;

/// How far the agent can go.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum ChatMode {
    /// It reads and answers.
    #[default]
    Read,
    /// It asks before every command that does something and every change.
    Ask,
    /// It changes the files of the projects; it asks for the rest.
    Edits,
    /// Its tool judges each thing and asks only about what looks risky.
    Auto,
}

impl ChatMode {
    pub fn acts(self) -> bool {
        self != ChatMode::Read
    }
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum PermitKind {
    Run,
    Change,
    Read,
    Other,
}

/// Something the agent wants to do and the user has to allow.
#[derive(Serialize, Clone, PartialEq, Debug, specta::Type)]
pub struct ChatPermit {
    pub id: i64,
    pub kind: PermitKind,
    /// What it is for, as the agent tells the user; "" if it does not say.
    pub why: String,
    /// The folder of a command, the file of a change or of what it reads, or the tool; "" if
    /// there is nothing to say.
    pub place: String,
    /// The command or the change, as it is.
    pub what: String,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum PermitAnswer {
    Yes,
    /// This and whatever else it asks for in this answer.
    All,
    No,
}

/// What a tool asks for, with what it is sent back in each case.
#[derive(PartialEq, Debug)]
pub struct Permit {
    pub shown: ChatPermit,
    pub yes: Value,
    pub no: Value,
}

impl Permit {
    pub fn new(kind: PermitKind, why: &str, place: &str, what: String, yes: Value, no: Value) -> Permit {
        // The last thing it said, which is what it is about to do.
        let why = why.trim().rsplit("\n\n").next().unwrap_or("");
        Permit { shown: ChatPermit { id: 0, kind, why: clip(&why.split_whitespace().collect::<Vec<_>>().join(" "), 600), place: place.into(), what }, yes, no }
    }
}

// ---------------- what is shown of a change ----------------

/// What changes from one text to another: "- " what goes and "+ " what comes, line by line.
pub fn diff(old: &str, new: &str) -> String {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|(x, y)| x == y).count();
    let gone = a[head..a.len() - tail].iter().map(|l| format!("- {l}\n"));
    let come = b[head..b.len() - tail].iter().map(|l| format!("+ {l}\n"));
    short(&gone.chain(come).collect::<String>())
}

pub fn short(s: &str) -> String {
    match s.char_indices().nth(CHANGE_MAX) {
        Some((i, _)) => format!("{}\n…", &s[..i]),
        None => s.trim_end().into(),
    }
}

pub fn pretty(v: &Value) -> String {
    short(&serde_json::to_string_pretty(v).unwrap_or_default())
}

// ---------------- Claude Code ----------------

/// What Claude Code and Antigravity are told when the user says no.
pub const DENIED: &str = "The user did not allow it. Do not try it another way: go on with the rest, or say what was left undone.";

/// Its request over the pipes. `said`: what it has just written, which explains a change. Any
/// other request is refused, so that it does not wait for ever.
pub fn claude(v: &Value, said: &str) -> std::result::Result<Permit, Value> {
    let (r, input) = (&v["request"], &v["request"]["input"]);
    let reply = |kind: &str, key: &str, with: Value| json!({ "type": "control_response", "response": { "subtype": kind, "request_id": v["request_id"], key: with } });
    if r["subtype"] != "can_use_tool" {
        return Err(reply("error", "error", json!("not supported")));
    }
    let s = |k: &str| input[k].as_str().unwrap_or("");
    let (kind, why, place, what) = match r["tool_name"].as_str().unwrap_or("") {
        "Bash" | "PowerShell" => (PermitKind::Run, s("description"), "", s("command").to_string()),
        "Edit" => (PermitKind::Change, said, s("file_path"), diff(s("old_string"), s("new_string"))),
        // It takes the place of what the file has now.
        "Write" => (PermitKind::Change, said, s("file_path"), diff(&std::fs::read_to_string(s("file_path")).unwrap_or_default(), s("content"))),
        // Outside the projects.
        "Read" | "Grep" | "Glob" => (PermitKind::Read, said, input["file_path"].as_str().unwrap_or(s("path")), pretty(input)),
        name => (PermitKind::Other, said, name, pretty(input)),
    };
    let yes = reply("success", "response", json!({ "behavior": "allow", "updatedInput": input }));
    let no = reply("success", "response", json!({ "behavior": "deny", "message": DENIED }));
    Ok(Permit::new(kind, why, place, what, yes, no))
}

// ---------------- what does not have to be asked ----------------

/// Ordinary files of the projects, which is what the user accepts beforehand with `Edits`. The
/// ones that begin with a dot, or are in a folder that does, may set up what runs later: they are
/// still asked about.
pub fn plain(files: &[PathBuf], roots: &[PathBuf]) -> bool {
    let one = |f: &PathBuf| {
        let f = PathBuf::from(f.to_string_lossy().replace('/', "\\"));
        let own = |r: &PathBuf| {
            let inside = f.components().skip(r.components().count());
            within(&f, r) && inside.clone().count() > 0 && inside.into_iter().all(|c| !c.as_os_str().to_string_lossy().starts_with('.'))
        };
        !f.components().any(|c| c == Component::ParentDir) && roots.iter().any(own)
    };
    !files.is_empty() && files.iter().all(one)
}

// ---------------- Antigravity ----------------

/// The folder Antigravity runs in. The user's own settings may let it change files or run commands
/// without asking: a hook in that folder makes it ask, and their settings are not touched. If the
/// hook failed, what is done without asking stops the answer (rpc.rs).
pub fn hold(dir: &Path, mode: ChatMode) -> Result<PathBuf> {
    if !matches!(mode, ChatMode::Ask | ChatMode::Edits) {
        return Ok(dir.into());
    }
    let tools = "run_command|.*(write|edit|replace|sed|delete|move|notebook).*";
    let dir = dir.join("ask");
    let hook = json!({ "type": "command", "command": "echo {\"decision\":\"force_ask\"}", "timeout": 10 });
    let all = json!({ "vertice": { "PreToolUse": [{ "matcher": tools, "hooks": [hook] }] } });
    write_atomic(&dir.join(".agents").join("hooks.json"), all.to_string().as_bytes())?;
    Ok(dir)
}

// ---------------- what the agent is told ----------------

const ACT: &str = r#"You can do things here, not only say them: run commands and change the files of the projects. When they ask you to do something (run, install, start, fix, change, create, delete...), do it with your tools and end by saying, in a line or two, what was done and what was not. Do only what they ask: a question or a note changes nothing, and nothing is committed, pushed, published or sent unless they say so.
- {leave} So do not ask for permission in your answer: use the tool.{how}
- The user may not know how to program. {where} is for them, and it is what they read to decide: they only see the command itself if they want to. Write it in their language, in one or two short sentences: what it does, to what (by the name they use, not its path) and what for. If it deletes, replaces, sends or installs something, or cannot be undone, say so. Leave out the name of the program and its options. For example: "Deletes the compiled files of Shop to build it again. Its code is not touched." It has to be true and leave nothing out.
- One thing per command, so that each can be understood on its own.
- Before each change in a file, even if it goes together with something else, write a line for them with what it changes and what for: it is all they are shown of it to decide.
- You start in an empty folder of the app: go to each project by its full path. Before changing one, read its AGENTS.md or CLAUDE.md, if it has them, and follow them.
- What they do not allow is not done another way: go on with the rest, or say what was left undone.
- What is still running when you answer is closed. Something that has to stay open (a server, a program) is started apart, in its own window.
- The notes are still filed only with the block, never with your tools."#;

/// How the agent has to act, to go with a message.
pub fn rules(agent: ChatAgent, mode: ChatMode) -> String {
    let leave = match mode {
        ChatMode::Read => return String::new(),
        ChatMode::Ask => "The app itself asks them before each command that does something and before each change in a file.",
        ChatMode::Edits => "The app itself asks them before each command that does something; the files of the projects you can change without more ado.",
        ChatMode::Auto => "The app itself asks them, only about what looks risky.",
    };
    let place = match agent {
        ChatAgent::Claude => "The description of every command",
        ChatAgent::Codex => "The justification of every command",
        ChatAgent::Gemini => "The toolSummary of every command",
    };
    let how = match (agent, mode) {
        (ChatAgent::Codex, ChatMode::Auto) => {
            " Inside the folders of <projects> you can write. A command that uses the network or writes anywhere else is run with escalated permissions and its justification."
        }
        (ChatAgent::Codex, _) => " The sandbox is read-only on purpose, so that they are asked, and is no reason to stop: a command that writes, installs or uses the network is run with escalated permissions and its justification, as a statement and not as a question; files are changed with apply_patch.",
        _ => "",
    };
    ACT.replace("{leave}", leave).replace("{how}", how).replace("{where}", place)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_of_claude_goes_with_what_it_is_for() {
        let v = json!({ "type": "control_request", "request_id": "r1", "request": { "subtype": "can_use_tool", "tool_name": "PowerShell",
            "input": { "command": "Remove-Item dist -Recurse", "description": "Deletes the compiled files" } } });
        let p = claude(&v, "I will clean it").unwrap();
        assert_eq!((p.shown.kind, p.shown.why.as_str(), p.shown.what.as_str()), (PermitKind::Run, "Deletes the compiled files", "Remove-Item dist -Recurse"));
        // What is allowed is what was shown.
        assert_eq!(p.yes["response"]["response"], json!({ "behavior": "allow", "updatedInput": v["request"]["input"] }));
        assert_eq!((&p.yes["response"]["request_id"], &p.no["response"]["response"]["behavior"]), (&json!("r1"), &json!("deny")));
        let other = claude(&json!({ "type": "control_request", "request_id": "r2", "request": { "subtype": "x" } }), "").unwrap_err();
        assert_eq!((&other["response"]["subtype"], &other["response"]["request_id"]), (&json!("error"), &json!("r2")));
    }

    #[test]
    fn a_change_goes_with_what_was_said_before_it() {
        let edit = |tool: &str, input: Value| {
            claude(&json!({ "request_id": "r", "request": { "subtype": "can_use_tool", "tool_name": tool, "input": input } }), "First.\n\nThe button\ngoes green.").unwrap().shown
        };
        let p = edit("Edit", json!({ "file_path": r"C:\p\a.css", "old_string": "a {\n  color: red;\n}", "new_string": "a {\n  color: green;\n}" }));
        assert_eq!(
            (p.kind, p.why.as_str(), p.place.as_str(), p.what.as_str()),
            (PermitKind::Change, "The button goes green.", r"C:\p\a.css", "-   color: red;\n+   color: green;")
        );
        // A whole file says what it takes the place of.
        let file = std::env::temp_dir().join(format!("vertice-permit-{}.txt", std::process::id()));
        std::fs::write(&file, "one\ntwo\n").unwrap();
        assert_eq!(edit("Write", json!({ "file_path": file, "content": "one\n2\n" })).what, "- two\n+ 2");
        std::fs::remove_file(&file).unwrap();
        assert_eq!(edit("Write", json!({ "file_path": file, "content": "new" })).what, "+ new");
        let p = edit("Read", json!({ "file_path": r"D:\x.txt" }));
        assert_eq!((p.kind, p.place.as_str()), (PermitKind::Read, r"D:\x.txt"));
        let p = edit("Other", json!({ "x": 1 }));
        assert!(p.kind == PermitKind::Other && p.place == "Other" && p.what.contains("\"x\": 1"));
        assert_eq!((diff("a", "a").as_str(), diff("", "a\nb").as_str(), diff("a\nb\nc", "a\nc").as_str()), ("", "+ a\n+ b", "- b"));
    }

    #[test]
    fn only_ordinary_files_of_the_projects_go_without_asking() {
        let roots = [PathBuf::from(r"C:\shop"), PathBuf::from(r"D:\lib\")];
        let ok = |files: &[&str]| plain(&files.iter().map(PathBuf::from).collect::<Vec<_>>(), &roots);
        assert!(ok(&[r"C:\Shop\src\a.ts", "D:/lib/b.rs"]));
        for bad in [r"C:\shop2\a.ts", r"C:\shop\.git\hooks\pre-commit", r"C:\shop\.env", r"C:\shop\..\x.ts", r"C:\shop", r"a.ts"] {
            assert!(!ok(&[r"C:\shop\a.ts", bad]), "{bad}");
        }
        assert!(!ok(&[]));
    }

    #[test]
    fn antigravity_is_made_to_ask() {
        let dir = std::env::temp_dir().join(format!("vertice-hold-{}", std::process::id()));
        let at = hold(&dir, ChatMode::Ask).unwrap();
        let v: Value = serde_json::from_slice(&std::fs::read(at.join(".agents").join("hooks.json")).unwrap()).unwrap();
        let ask = &v["vertice"]["PreToolUse"][0];
        assert!(ask["matcher"].as_str().unwrap().contains("write") && ask["hooks"][0]["command"].as_str().unwrap().contains(r#"{"decision":"force_ask"}"#));
        assert_eq!(hold(&dir, ChatMode::Edits).unwrap(), at);
        assert_eq!([hold(&dir, ChatMode::Read).unwrap(), hold(&dir, ChatMode::Auto).unwrap()], [dir.clone(), dir.clone()]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn each_agent_is_told_where_to_explain_a_command() {
        for (agent, place) in [(ChatAgent::Claude, "The description of"), (ChatAgent::Codex, "The justification of"), (ChatAgent::Gemini, "The toolSummary of")] {
            for mode in [ChatMode::Ask, ChatMode::Edits, ChatMode::Auto] {
                let s = rules(agent, mode);
                assert!(s.contains(place) && !s.contains(['{', '}']), "{s}");
                assert_eq!(s.contains("read-only on purpose"), agent == ChatAgent::Codex && mode != ChatMode::Auto);
            }
            assert_eq!(rules(agent, ChatMode::Read), "");
        }
    }
}
