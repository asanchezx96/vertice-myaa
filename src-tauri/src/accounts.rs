//! What each sign-in place shows: who is signed in and the plan limits.
//!
//! A sign-in place is where Claude Code / Codex keep a login: the normal one (~/.claude,
//! ~/.codex) or the folder of an extra account (~/.claude-cuentas/<id>/claude, .../codex).
//! You sign in once in each place through the tool itself. This app never reads, copies
//! or stores tokens and never calls the providers with them; it only reads what the tools
//! write for display:
//!  - Claude: `oauthAccount` (who) and `cachedUsageUtilization` (5 h / weekly limits) from
//!    that place's .claude.json, both written by Claude Code itself;
//!  - Codex: the email and plan inside auth.json's id_token (decoded here, never kept) and
//!    the `rate_limits` Codex writes into its session logs.
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::i18n::tr;
use crate::paths;
use crate::providers::LimitWindow;
use crate::signin::{self, SignIn};
use crate::util::{decode_jwt, iso_to_ms, mtime_ms, now_ms, read_json, str_at};

#[derive(Serialize, Clone, Default, Debug, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ToolInfo {
    pub signed_in: bool,
    /// Who pays for what it uses.
    pub sign_in: SignIn,
    /// There is a plan here too, but a key or a cloud provider is used instead of it.
    pub plan_unused: bool,
    pub email: String,
    pub plan: String,
    pub windows: Vec<LimitWindow>,
    /// When the tool last wrote these limits (ms).
    pub fetched_at: Option<i64>,
    /// The tool wrote its limits in a shape this version does not understand.
    pub warning: Option<String>,
    /// Days since the tool last renewed its login file (only its date is looked at).
    pub auth_age_days: Option<i64>,
}

/// Days since `file` was last written, if it exists. The file is never opened.
fn age_days(file: &Path) -> Option<i64> {
    mtime_ms(file).map(|m| ((now_ms() - m) / 86_400_000).max(0))
}

pub fn format_warning() -> &'static str {
    tr("Unrecognized limits format (a new version of the tool?): update Vértice", "Formato de límites no reconocido (¿nueva versión de la herramienta?): actualiza Vértice")
}

/// A window whose reset time has passed is back at 0 %, whatever the last reading said.
/// `minutes` is the window's length and `at` when the reading was taken (for the projection).
fn window(key: &str, label: String, pct: f64, resets_at: Option<i64>, minutes: Option<i64>, at: Option<i64>) -> LimitWindow {
    let pct = if resets_at.is_some_and(|r| r < now_ms()) { 0.0 } else { pct };
    let eta = crate::providers::eta(pct, resets_at, minutes, at).filter(|&t| t > now_ms());
    LimitWindow { key: key.into(), label, pct, resets_at, minutes, eta }
}

/// "claude_max" → "Max", "plus" → "Plus".
fn plan_name(raw: &str) -> String {
    let s = raw.strip_prefix("claude_").unwrap_or(raw).replace('_', " ");
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

// ---------------- Claude ----------------

/// Claude Code keeps its global config next to the folder when CLAUDE_CONFIG_DIR is set,
/// and in ~/.claude.json for the normal place.
fn claude_global(dir: &Path) -> PathBuf {
    let p = paths::get();
    if dir == p.claude_dir {
        p.claude_global.clone()
    } else {
        dir.join(".claude.json")
    }
}

pub fn claude_info(dir: &Path) -> ToolInfo {
    read_claude(dir, |plan| signin::claude(dir, plan))
}

/// `sign_in`: how it is signed in, given whether the files have a plan (see signin.rs).
fn read_claude(dir: &Path, sign_in: impl Fn(bool) -> (SignIn, bool)) -> ToolInfo {
    let g = read_json(&claude_global(dir)).unwrap_or_default();
    let acc = g.get("oauthAccount").filter(|a| a.is_object());
    // Only whether the login file exists: it is never opened.
    let (sign_in, plan_unused) = sign_in(acc.is_some() && dir.join(".credentials.json").exists());
    if !plan_unused && !matches!(sign_in, SignIn::Plan | SignIn::None) {
        // The files may still name a plan that was left.
        return ToolInfo { signed_in: true, sign_in, ..Default::default() };
    }
    let mut info = ToolInfo {
        signed_in: sign_in != SignIn::None,
        sign_in,
        plan_unused,
        email: acc.and_then(|a| str_at(a, &["emailAddress"])).unwrap_or("").to_string(),
        plan: acc.and_then(|a| str_at(a, &["organizationType"])).map(plan_name).unwrap_or_default(),
        auth_age_days: age_days(&dir.join(".credentials.json")),
        ..Default::default()
    };
    if plan_unused {
        // Its limits do not move: what is used is charged to the key.
        return info;
    }
    let Some(u) = g.get("cachedUsageUtilization") else { return info };
    // A reading left by an account that is no longer the one signed in here is ignored.
    if str_at(u, &["accountUuid"]) != acc.and_then(|a| str_at(a, &["accountUuid"])) {
        return info;
    }
    info.fetched_at = u.get("fetchedAtMs").and_then(Value::as_i64);
    for (key, label, mins) in [
        ("five_hour", tr("Session (5 h)", "Sesión (5 h)"), 300),
        ("seven_day", tr("Weekly", "Semanal"), 10080),
        ("seven_day_opus", tr("Weekly Opus", "Semanal Opus"), 10080),
        ("seven_day_sonnet", tr("Weekly Sonnet", "Semanal Sonnet"), 10080),
    ] {
        let Some(w) = u.pointer(&format!("/utilization/{key}")).filter(|w| w.is_object()) else { continue };
        let Some(pct) = w.get("utilization_precise").and_then(Value::as_f64).or_else(|| w.get("utilization").and_then(Value::as_f64)) else {
            continue;
        };
        info.windows.push(window(key, label.into(), pct, str_at(w, &["resets_at"]).and_then(iso_to_ms), Some(mins), info.fetched_at));
    }
    // There is a reading with windows in it, but none had the fields above.
    let any = u.get("utilization").and_then(Value::as_object).is_some_and(|o| o.values().any(|v| !v.is_null()));
    if info.windows.is_empty() && any {
        info.warning = Some(format_warning().into());
    }
    info
}

// ---------------- Codex ----------------

pub fn codex_info(dir: &Path) -> ToolInfo {
    let mut info = ToolInfo { auth_age_days: age_days(&dir.join("auth.json")), ..Default::default() };
    if let Some(a) = read_json(&dir.join("auth.json")) {
        if let Some(claims) = str_at(&a, &["tokens", "id_token"]).and_then(decode_jwt) {
            info.signed_in = true;
            info.sign_in = SignIn::Plan;
            info.email = str_at(&claims, &["email"]).unwrap_or("").to_string();
            info.plan = str_at(&claims, &["https://api.openai.com/auth", "chatgpt_plan_type"]).map(plan_name).unwrap_or_default();
        } else if a.get("OPENAI_API_KEY").is_some_and(|k| !k.is_null()) {
            info.signed_in = true;
            info.sign_in = SignIn::Key;
        }
    }
    if info.sign_in == SignIn::Key {
        // The limits in its logs are the ones of a plan it had before.
        return info;
    }
    match latest_rate_limits(&dir.join("sessions")) {
        Some(Ok((windows, at))) => {
            info.windows = windows;
            info.fetched_at = Some(at);
        }
        Some(Err(())) => info.warning = Some(format_warning().into()),
        None => {}
    }
    info
}

/// Newest session logs first: the folders are sessions/YYYY/MM/DD, so the last names
/// are the newest days; within them, by modification time.
fn newest_logs(sessions: &Path, max: usize) -> Vec<PathBuf> {
    fn sorted_dirs(d: &Path) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = fs::read_dir(d).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default();
        v.sort();
        v.reverse();
        v
    }
    let mut out = Vec::new();
    for y in sorted_dirs(sessions) {
        for m in sorted_dirs(&y) {
            for d in sorted_dirs(&m) {
                let mut files: Vec<(i64, PathBuf)> = fs::read_dir(&d)
                    .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).map(|p| (mtime_ms(&p).unwrap_or(0), p)).collect())
                    .unwrap_or_default();
                files.sort_by_key(|f| std::cmp::Reverse(f.0));
                out.extend(files.into_iter().map(|f| f.1));
                if out.len() >= max {
                    out.truncate(max);
                    return out;
                }
            }
        }
    }
    out
}

/// The last `rate_limits` block Codex wrote (it adds one to the log after each reply).
/// `Some(Err)`: there were blocks with data in them, but none in a shape this code knows.
fn latest_rate_limits(sessions: &Path) -> Option<std::result::Result<(Vec<LimitWindow>, i64), ()>> {
    const TAIL: u64 = 512 * 1024;
    let mut unknown = false;
    for f in newest_logs(sessions, 4) {
        let Ok(mut file) = File::open(&f) else { continue };
        let len = file.metadata().map(|m| m.len()).unwrap_or(0);
        let _ = file.seek(SeekFrom::Start(len.saturating_sub(TAIL)));
        let mut text = String::new();
        if file.read_to_string(&mut text).is_err() {
            let mut bytes = Vec::new();
            let _ = file.seek(SeekFrom::Start(len.saturating_sub(TAIL)));
            let _ = file.read_to_end(&mut bytes);
            text = String::from_utf8_lossy(&bytes).into_owned();
        }
        for line in text.lines().rev().filter(|l| l.contains("\"rate_limits\"")) {
            let Ok(j) = serde_json::from_str::<Value>(line) else { continue };
            let Some(rl) = j.pointer("/payload/rate_limits").filter(|r| r.is_object()) else { continue };
            let at = str_at(&j, &["timestamp"]).and_then(iso_to_ms).unwrap_or_else(|| mtime_ms(&f).unwrap_or(0));
            let mut windows = Vec::new();
            for key in ["primary", "secondary"] {
                let Some(w) = rl.get(key).filter(|w| w.is_object()) else { continue };
                let Some(pct) = w.get("used_percent").and_then(Value::as_f64) else { continue };
                let mins = w.get("window_minutes").and_then(Value::as_i64).unwrap_or(0);
                let mins_opt = (mins > 0).then_some(mins);
                let label = match mins {
                    300 => tr("Session (5 h)", "Sesión (5 h)").to_string(),
                    10080 => tr("Weekly", "Semanal").to_string(),
                    0 => key.to_string(),
                    m => format!("{} h", (m as f64 / 60.0).round()),
                };
                let resets = w.get("resets_at").and_then(Value::as_i64).map(|s| s * 1000).or_else(|| w.get("resets_in_seconds").and_then(Value::as_i64).map(|s| at + s * 1000));
                windows.push(window(key, label, pct, resets, mins_opt, Some(at)));
            }
            if !windows.is_empty() {
                return Some(Ok((windows, at)));
            }
            unknown |= rl.as_object().is_some_and(|o| o.values().any(|v| v.is_object()));
        }
    }
    unknown.then_some(Err(()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_rate_limits_from_a_log() {
        let dir = std::env::temp_dir().join(format!("vertice-test-{}", std::process::id()));
        let day = dir.join("2026").join("12").join("15");
        fs::create_dir_all(&day).unwrap();
        let line = r#"{"timestamp":"2026-12-15T20:00:00Z","type":"event_msg","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":11.0,"window_minutes":300,"resets_at":4102444800},"secondary":{"used_percent":44.0,"window_minutes":10080,"resets_at":4102444800}}}}"#;
        fs::write(day.join("rollout-a.jsonl"), format!("{{\"x\":1}}\n{line}\n{{\"y\":2}}\n")).unwrap();
        let (w, at) = latest_rate_limits(&dir).unwrap().unwrap();
        fs::remove_dir_all(&dir).ok();
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].label, "Session (5 h)");
        assert_eq!(w[1].pct, 44.0);
        assert_eq!(w[1].minutes, Some(10080));
        assert!(at > 0);
    }

    #[test]
    fn codex_rate_limits_in_an_unknown_shape() {
        let dir = std::env::temp_dir().join(format!("vertice-test-rl-{}", std::process::id()));
        let day = dir.join("2026").join("12").join("15");
        fs::create_dir_all(&day).unwrap();
        let line = r#"{"timestamp":"2026-12-15T20:00:00Z","payload":{"rate_limits":{"hourly":{"usage":0.3}}}}"#;
        fs::write(day.join("rollout-a.jsonl"), format!("{line}\n")).unwrap();
        let r = latest_rate_limits(&dir);
        fs::remove_dir_all(&dir).ok();
        assert!(matches!(r, Some(Err(()))));
    }

    #[test]
    fn claude_limits_from_its_config() {
        let dir = std::env::temp_dir().join(format!("vertice-test-cl-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let g = r#"{"oauthAccount":{"accountUuid":"u1","emailAddress":"a@b.c","organizationType":"claude_max"},
            "cachedUsageUtilization":{"accountUuid":"u1","fetchedAtMs":1,"utilization":{
              "five_hour":{"utilization":12,"resets_at":"2100-01-01T00:00:00Z"},
              "seven_day":{"utilization_precise":55.5,"resets_at":"2100-01-01T00:00:00Z"}}}}"#;
        fs::write(dir.join(".claude.json"), g).unwrap();
        let files = |plan: bool| (if plan { SignIn::Plan } else { SignIn::None }, false);
        let i = read_claude(&dir, files);
        assert_eq!(i.email, "a@b.c");
        assert_eq!(i.plan, "Max");
        assert!(!i.signed_in); // no .credentials.json
        assert_eq!(i.windows.len(), 2);
        assert_eq!(i.windows[1].pct, 55.5);
        assert!(i.warning.is_none());

        // Another account's reading is ignored; a reading in a new shape is flagged.
        fs::write(dir.join(".claude.json"), g.replace(r#""accountUuid":"u1","fetchedAtMs""#, r#""accountUuid":"u2","fetchedAtMs""#)).unwrap();
        assert!(read_claude(&dir, files).windows.is_empty());
        let odd = r#"{"oauthAccount":{"accountUuid":"u1"},"cachedUsageUtilization":{"accountUuid":"u1","utilization":{"session":{"used":0.4}}}}"#;
        fs::write(dir.join(".claude.json"), odd).unwrap();
        assert!(read_claude(&dir, files).warning.is_some());

        // With a key there are no limits, and the plan of before is not named...
        fs::write(dir.join(".claude.json"), g).unwrap();
        let i = read_claude(&dir, |_| (SignIn::Key, false));
        assert!(i.signed_in && i.windows.is_empty() && i.email.is_empty());
        // ...unless it is still there, without being used.
        fs::write(dir.join(".credentials.json"), "{}").unwrap();
        assert_eq!(read_claude(&dir, files).sign_in, SignIn::Plan);
        let i = read_claude(&dir, |plan| (SignIn::Key, plan));
        assert!(i.plan_unused && i.plan == "Max" && i.windows.is_empty());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn codex_with_a_key() {
        let dir = std::env::temp_dir().join(format!("vertice-test-ck-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("auth.json"), r#"{"OPENAI_API_KEY":"example","tokens":null}"#).unwrap();
        let i = codex_info(&dir);
        fs::remove_dir_all(&dir).ok();
        assert!(i.signed_in && i.sign_in == SignIn::Key && i.email.is_empty());
    }
}
