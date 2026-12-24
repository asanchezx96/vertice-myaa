//! Who pays for what Claude Code uses in each sign-in place: a plan, an API key or a cloud
//! provider. With a plan its own files say it (accounts.rs); the rest is known by asking the tool
//! (`claude auth status`), only when something points to it. No key is kept, shown or sent: of a
//! variable or of settings.json only whether it has one is looked at.
//!
//! A key wins over a plan (code.claude.com/docs/en/authentication): with ANTHROPIC_API_KEY among
//! the Windows variables, every account is charged to that key, and nothing says so.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;

use crate::cli::ChatAgent;
use crate::engine::lock;
use crate::paths;
use crate::util::{mtime_ms, read_json, str_at, Result};

/// How a tool is signed in, which is who pays for it.
#[derive(Serialize, Clone, Copy, Default, PartialEq, Eq, Debug, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum SignIn {
    /// Not signed in.
    #[default]
    None,
    /// A subscription, with its limits.
    Plan,
    /// An API key: no plan limits, each use is charged.
    Key,
    /// Amazon Bedrock, Google Vertex AI or Microsoft Foundry: charged there.
    Cloud,
    /// Signed in in a way this version does not know.
    Other,
}

const KEYS: [&str; 2] = ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN"];
const CLOUDS: [&str; 3] = ["CLAUDE_CODE_USE_BEDROCK", "CLAUDE_CODE_USE_VERTEX", "CLAUDE_CODE_USE_FOUNDRY"];
/// `claude auth status` takes less than a second.
const ASK_TIME: Duration = Duration::from_secs(10);
/// An answer is good until the files change; after this long it is asked again anyway.
const GOOD_FOR: Duration = Duration::from_secs(10 * 60);

fn in_windows(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|v| !v.is_empty())
}

/// The variable that makes Claude Code use a key in every account, if Windows has one.
pub fn windows_key() -> Option<&'static str> {
    KEYS.into_iter().find(|k| in_windows(k))
}

/// What the settings of the place and the Windows variables point to. In settings.json a
/// variable replaces the Windows one, and "" cancels it.
fn hint(settings: &Value, windows: impl Fn(&str) -> bool) -> SignIn {
    let on = |name: &str| match str_at(settings, &["env", name]) {
        Some(v) => !matches!(v.trim(), "" | "0" | "false"),
        None => windows(name),
    };
    if CLOUDS.into_iter().any(on) {
        SignIn::Cloud
    } else if KEYS.into_iter().any(on) || str_at(settings, &["apiKeyHelper"]).is_some_and(|c| !c.trim().is_empty()) {
        SignIn::Key
    } else {
        SignIn::None
    }
}

/// What `claude auth status` says.
fn parse(out: &str) -> Option<SignIn> {
    let v: Value = serde_json::from_str(out.trim()).ok()?;
    Some(match (v["loggedIn"].as_bool()?, str_at(&v, &["authMethod"]).unwrap_or("")) {
        (false, _) | (_, "none") => SignIn::None,
        (_, "claude.ai" | "oauth_token") => SignIn::Plan,
        (_, "api_key" | "api_key_helper") => SignIn::Key,
        (_, "third_party") => SignIn::Cloud,
        _ => SignIn::Other,
    })
}

/// What an answer depends on: when it is another, it is asked again.
type Stamp = ([Option<i64>; 3], [bool; 5]);

fn stamp(dir: &Path) -> Stamp {
    // The Console sign-in without a key is kept here, for every account.
    let console = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Anthropic").join("configs");
    let [a, b] = KEYS.map(in_windows);
    let [c, d, e] = CLOUDS.map(in_windows);
    ([mtime_ms(&dir.join(".credentials.json")), mtime_ms(&dir.join("settings.json")), mtime_ms(&console)], [a, b, c, d, e])
}

struct Told {
    stamp: Stamp,
    at: Instant,
    /// None: the tool is not there or gave no answer.
    said: Option<SignIn>,
}

static TOLD: Mutex<Option<HashMap<PathBuf, Told>>> = Mutex::new(None);

/// Forgets the answers: the user wants everything read again.
pub fn forget() {
    *lock(&TOLD) = None;
}

fn ask(dir: &Path) -> Option<SignIn> {
    let now = stamp(dir);
    if let Some(t) = lock(&TOLD).as_ref().and_then(|m| m.get(dir)).filter(|t| t.stamp == now && t.at.elapsed() < GOOD_FOR) {
        return t.said;
    }
    let said = ChatAgent::Claude.exe().and_then(|exe| {
        let mut cmd = Command::new(exe);
        // Not in a project, whose own settings would count.
        cmd.args(["auth", "status"]).current_dir(std::env::temp_dir()).env_remove("CLAUDE_CONFIG_DIR");
        if dir != paths::get().claude_dir {
            cmd.env("CLAUDE_CONFIG_DIR", dir);
        }
        // It ends with an error when there is no one signed in, and says so too.
        parse(&crate::util::output(&mut cmd, ASK_TIME)?.1)
    });
    lock(&TOLD).get_or_insert_default().insert(dir.to_path_buf(), Told { stamp: now, at: Instant::now(), said });
    said
}

/// How Claude Code is signed in at `dir`, and whether it leaves unused the plan that is there
/// (`plan`: its files have one).
pub fn claude(dir: &Path, plan: bool) -> (SignIn, bool) {
    let hint = hint(&read_json(&dir.join("settings.json")).unwrap_or_default(), in_windows);
    if plan && hint == SignIn::None {
        return (SignIn::Plan, false);
    }
    let real = ask(dir).unwrap_or(match hint {
        SignIn::None if plan => SignIn::Plan,
        h => h,
    });
    (real, plan && matches!(real, SignIn::Key | SignIn::Cloud))
}

/// What a new settings.json starts with. Empty, it is as if there were no key.
const KEY_FILE: &str = "{\n  \"env\": {\n    \"ANTHROPIC_API_KEY\": \"\"\n  }\n}\n";

/// Opens settings.json of a sign-in place, where Claude Code itself takes the key from. What it
/// already has is left as it is.
pub fn open_key_file(dir: &Path) -> Result<()> {
    let file = dir.join("settings.json");
    if !file.exists() {
        std::fs::create_dir_all(dir)?;
        std::fs::write(&file, KEY_FILE)?;
    }
    Command::new("notepad.exe").arg(&file).spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_key_or_a_provider_is_noticed() {
        let none = |_: &str| false;
        let key = |n: &str| n == "ANTHROPIC_API_KEY";
        assert_eq!(hint(&Value::Null, none), SignIn::None);
        assert_eq!(hint(&Value::Null, key), SignIn::Key);
        assert_eq!(hint(&json!({ "env": { "ANTHROPIC_API_KEY": "example" } }), none), SignIn::Key);
        assert_eq!(hint(&json!({ "apiKeyHelper": "get-key.cmd" }), none), SignIn::Key);
        // Empty in the settings: the Windows one does not count in this account.
        assert_eq!(hint(&json!({ "env": { "ANTHROPIC_API_KEY": "" } }), key), SignIn::None);
        // A provider wins over a key; "0" turns it off.
        assert_eq!(hint(&json!({ "env": { "CLAUDE_CODE_USE_BEDROCK": "1" } }), key), SignIn::Cloud);
        assert_eq!(hint(&json!({ "env": { "CLAUDE_CODE_USE_VERTEX": "0" } }), none), SignIn::None);
    }

    #[test]
    fn a_new_key_file_has_no_key_yet() {
        let v: Value = serde_json::from_str(KEY_FILE).unwrap();
        assert_eq!(hint(&v, |_| false), SignIn::None);
    }

    #[test]
    fn what_the_tool_answers() {
        let say = |logged: bool, how: &str| parse(&json!({ "loggedIn": logged, "authMethod": how, "apiProvider": "firstParty" }).to_string());
        assert_eq!(say(false, "none"), Some(SignIn::None));
        assert_eq!(say(true, "claude.ai"), Some(SignIn::Plan));
        assert_eq!(say(true, "api_key"), Some(SignIn::Key));
        assert_eq!(say(true, "api_key_helper"), Some(SignIn::Key));
        assert_eq!(say(true, "third_party"), Some(SignIn::Cloud));
        assert_eq!(say(true, "something new"), Some(SignIn::Other));
        // A version without that command.
        assert_eq!(parse("error: unknown command 'auth'"), None);
    }
}
