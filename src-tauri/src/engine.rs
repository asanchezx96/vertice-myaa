//! Application state and the operations shared by the UI commands, the tray and the
//! background poller. Each lock is taken on its own (never two at once), except
//! `folders` → `local` in `state()`.
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

use crate::i18n::{es, tr};
use crate::accounts::{claude_info, codex_info, ToolInfo};
use crate::folders::Folders;
use crate::providers::{gemini, Live};
use crate::usage::{Summary, UsageScanner};
use crate::util::{log, now_ms, Result};

pub const HOTKEY_LABEL: &str = "Control+Alt+U";
pub const LAUNCHER_HOTKEY_LABEL: &str = "Control+Alt+P";

#[derive(Default)]
pub struct UsageState {
    pub summary: Option<Summary>,
    pub errors: BTreeMap<String, String>,
    pub last_scan: i64,
}

/// What the tools wrote about each sign-in place, by account id.
#[derive(Default)]
pub struct LocalState {
    pub claude: HashMap<String, ToolInfo>,
    pub codex: HashMap<String, ToolInfo>,
    pub gemini: Option<(Live, i64)>,
    pub gemini_error: Option<String>,
}

/// A login file not renewed for this long may have expired.
pub const STALE_DAYS: i64 = 30;
const RECENT_MAX: usize = 8;

pub struct Core {
    pub data_dir: PathBuf,
    /// Last projects opened (newest first), for the tray menu.
    pub recent: Mutex<Vec<String>>,
    pub folders: Mutex<Folders>,
    pub scanner: Mutex<UsageScanner>,
    pub usage: Mutex<UsageState>,
    pub local: Mutex<LocalState>,
}

/// A poisoned lock only means another thread panicked mid-update; the data is still the
/// best we have, so keep going instead of taking the whole app down.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn tool_json(info: Option<&ToolInfo>, own: bool) -> Value {
    let mut v = serde_json::to_value(info.cloned().unwrap_or_default()).unwrap_or(Value::Null);
    v["own"] = json!(own);
    v
}

impl Core {
    pub fn new(data_dir: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&data_dir)?;
        Ok(Core {
            data_dir: data_dir.clone(),
            recent: Mutex::new(crate::util::read_json(&data_dir.join("recent.json")).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()),
            folders: Mutex::new(Folders::load(data_dir.join("folders.json"), &data_dir)),
            scanner: Mutex::new(UsageScanner::new(data_dir.join("usage-cache.json"))),
            usage: Mutex::new(UsageState::default()),
            local: Mutex::new(LocalState::default()),
        })
    }

    /// Everything the panel, the widget and the tray show.
    ///  - `accounts`: each account (normal first) with its Claude and Codex info;
    ///  - `providers.<tool>.profiles`: one entry per distinct sign-in place of that tool,
    ///    the most recently used marked `active` (the widget and the tray show that one).
    pub fn state(&self) -> Value {
        let places = lock(&self.folders).places();
        let local = lock(&self.local);
        let mut accounts = Vec::new();
        let mut per_tool: [Vec<Value>; 2] = [Vec::new(), Vec::new()];
        for pl in &places {
            let c = local.claude.get(&pl.id);
            let x = local.codex.get(&pl.id);
            accounts.push(json!({
                "id": pl.id, "name": pl.name, "normal": pl.id.is_empty(),
                "claude": tool_json(c, pl.own_claude), "codex": tool_json(x, pl.own_codex),
            }));
            for (i, (own, info)) in [(pl.own_claude, c), (pl.own_codex, x)].into_iter().enumerate() {
                let Some(info) = info.filter(|_| own) else { continue };
                per_tool[i].push(json!({
                    "id": pl.id, "label": pl.name, "email": info.email, "plan": info.plan, "signedIn": info.signed_in,
                    "live": { "windows": info.windows, "fetchedAt": info.fetched_at },
                }));
            }
        }
        let mut providers = serde_json::Map::new();
        for (key, name, mut list) in [("claude", "Claude", per_tool[0].clone()), ("codex", "Codex", per_tool[1].clone())] {
            let newest = list.iter().enumerate().max_by_key(|(_, p)| p["live"]["fetchedAt"].as_i64().unwrap_or(0)).map(|(i, _)| i);
            for (i, p) in list.iter_mut().enumerate() {
                p["active"] = json!(Some(i) == newest);
            }
            providers.insert(key.into(), json!({ "name": name, "profiles": list }));
        }
        let gem: Vec<Value> = local
            .gemini
            .iter()
            .map(|(l, at)| {
                json!({
                    "id": "gemini", "label": "", "email": l.email, "plan": l.plan, "signedIn": true, "active": true,
                    "live": { "windows": l.windows, "extra": l.extra, "fetchedAt": at },
                })
            })
            .collect();
        providers.insert("gemini".into(), json!({ "name": "Gemini", "profiles": gem, "liveError": local.gemini_error }));
        drop(local);
        let usage = lock(&self.usage);
        json!({
            "generatedAt": now_ms(),
            "lastScanAt": usage.last_scan,
            "usageErrors": usage.errors,
            "accounts": accounts,
            "providers": providers,
            "usage": usage.summary,
            "autostart": crate::autostart::enabled(),
            "lang": crate::i18n::lang(),
            "explorer": crate::shell::explorer_enabled(),
            "startMenu": lock(&self.folders).start_menu(),
            "hotkey": HOTKEY_LABEL,
            "launcherHotkey": LAUNCHER_HOTKEY_LABEL,
            "prices": crate::pricing::table_json(),
        })
    }

    /// Remembers an opened project for the tray's "Recent" list.
    pub fn note_open(&self, path: &str) {
        let mut r = lock(&self.recent);
        r.retain(|p| !p.eq_ignore_ascii_case(path));
        r.insert(0, path.to_string());
        r.truncate(RECENT_MAX);
        let _ = crate::util::write_atomic(&self.data_dir.join("recent.json"), &serde_json::to_vec(&*r).unwrap_or_default());
    }

    /// Whether Claude Code / Codex were used in `path` (or inside it) according to the history.
    fn tools_used(&self, path: &str) -> (bool, bool) {
        let base = path.trim_end_matches('\\').to_lowercase();
        let u = lock(&self.usage);
        let Some(sum) = u.summary.as_ref() else { return (false, false) };
        let mut used = (false, false);
        for (p, tools) in &sum.projects {
            let p = p.to_lowercase();
            if p == base || p.starts_with(&format!("{base}\\")) {
                used.0 |= tools.contains_key("claude");
                used.1 |= tools.contains_key("codex");
            }
        }
        used
    }

    /// Problems with the sign-in of the account that opens `path`, to tell before (or
    /// right after) opening it: no login, or a login file not renewed for STALE_DAYS.
    /// Claude always counts; Codex only if it was used in that project.
    pub fn session_issues(&self, path: &str) -> Vec<String> {
        let (id, exists, places) = {
            let f = lock(&self.folders);
            let (id, ok) = f.account_of(path);
            (id, ok, f.places())
        };
        let Some(pl) = places.iter().find(|p| p.id == id).filter(|_| exists) else { return Vec::new() };
        let (_, codex_used) = self.tools_used(path);
        let local = lock(&self.local);
        let mut out = Vec::new();
        for (name, info, matters) in [("Claude", local.claude.get(&id), true), ("Codex", local.codex.get(&id), codex_used)] {
            let Some(i) = info.filter(|_| matters) else { continue };
            if !i.signed_in {
                out.push(if es() {
                    format!("{name}: «{}» no tiene la sesión iniciada. Entra en {name} dentro de la ventana que se abra.", pl.name)
                } else {
                    format!("{name}: \"{}\" is not signed in. Sign in to {name} in the window that opens.", pl.name)
                });
            } else if let Some(d) = i.auth_age_days.filter(|&d| d >= STALE_DAYS) {
                out.push(if es() {
                    format!("{name}: la sesión de «{}» no se renueva desde hace {d} días; puede que te pida entrar de nuevo.", pl.name)
                } else {
                    format!("{name}: the sign-in of \"{}\" has not been renewed for {d} days; it may ask you to sign in again.", pl.name)
                });
            }
        }
        out
    }

    /// Reads folders.json again (after a restore) and refreshes what depends on it.
    pub fn reload_folders(&self) {
        let f = Folders::load(self.data_dir.join("folders.json"), &self.data_dir);
        f.sync_shortcuts();
        *lock(&self.folders) = f;
        self.refresh_local();
    }

    /// Project folders with their tokens (all) over the last `days` days, from the history.
    pub fn recent_projects(&self, days: i64) -> Vec<(String, i64)> {
        let since = crate::util::day_of_ms(now_ms() - days * 86_400_000).unwrap_or_default();
        let u = lock(&self.usage);
        let Some(sum) = u.summary.as_ref() else { return Vec::new() };
        sum.projects
            .iter()
            .map(|(p, tools)| {
                let t: i64 = tools.values().flat_map(|a| a.range(since.clone()..)).flat_map(|(_, m)| m.values()).map(|c| c.input + c.out + c.cr + c.cw).sum();
                (p.clone(), t)
            })
            .filter(|p| p.1 > 0)
            .collect()
    }

    /// Re-reads what Claude Code and Codex wrote in every sign-in place (local files only).
    pub fn refresh_local(&self) {
        let places = lock(&self.folders).places();
        let mut claude = HashMap::new();
        let mut codex = HashMap::new();
        for pl in &places {
            claude.insert(pl.id.clone(), claude_info(&pl.claude_dir));
            codex.insert(pl.id.clone(), codex_info(&pl.codex_dir));
        }
        let mut l = lock(&self.local);
        l.claude = claude;
        l.codex = codex;
    }

    /// Gemini quotas from the running Antigravity (local server).
    pub fn refresh_gemini(&self) {
        let r = gemini::live();
        let mut l = lock(&self.local);
        match r {
            Ok(live) => {
                l.gemini = Some((live, now_ms()));
                l.gemini_error = None;
            }
            Err(e) => {
                if l.gemini_error.as_deref() != Some(&e.0) {
                    log(format!("Gemini (Antigravity): {}", e.0));
                }
                l.gemini_error = Some(e.0)
            }
        }
    }

    pub fn refresh_usage(&self) {
        let (summary, errors) = lock(&self.scanner).scan();
        let mut u = lock(&self.usage);
        if errors != u.errors {
            for (k, v) in &errors {
                if u.errors.get(k) != Some(v) {
                    log(format!("{k} history: {v}"));
                }
            }
        }
        u.summary = Some(summary);
        u.errors = errors;
        u.last_scan = now_ms();
    }
}

/// State plus what only the app handle knows (whether the widget is shown).
pub fn state_for(app: &AppHandle) -> Value {
    let mut s = app.state::<std::sync::Arc<Core>>().state();
    s["widget"] = json!(crate::ui::widget_visible(app));
    s["notify"] = json!(app.try_state::<crate::notify::Notifier>().is_some_and(|n| n.enabled()));
    s["weekly"] = json!(app.try_state::<crate::notify::Notifier>().is_some_and(|n| n.weekly_enabled()));
    s["limitStats"] = app.try_state::<crate::limits::Limits>().map(|l| l.stats()).unwrap_or(Value::Null);
    s["staleDays"] = json!(STALE_DAYS);
    let core = app.state::<std::sync::Arc<Core>>();
    let recent: Vec<Value> = lock(&core.recent)
        .iter()
        .filter(|p| std::path::Path::new(p).exists())
        .take(5)
        .map(|p| json!({ "path": p, "name": std::path::Path::new(p).file_name().map(|n| n.to_string_lossy().trim_end_matches(".code-workspace").to_string()).unwrap_or_else(|| p.clone()) }))
        .collect();
    s["recent"] = json!(recent);
    s
}

/// Reopens, one after the other, the added folders that a VS Code window has open without
/// their account. Returns the names of the ones reopened.
pub fn reopen(app: &AppHandle) -> Result<Vec<String>> {
    let jobs = lock(&app.state::<std::sync::Arc<Core>>().folders).reopen_jobs()?;
    let mut done = Vec::new();
    for (name, mut cmd) in jobs {
        // open.ps1 exits with 10 when it reopened the folder.
        match cmd.status() {
            Ok(st) if st.code() == Some(10) => done.push(name),
            Ok(st) if st.code() != Some(0) => log(format!("Reopen {name}: open.ps1 ended with {st}")),
            Ok(_) => {}
            Err(e) => log(format!("Reopen {name}: {e}")),
        }
    }
    if !done.is_empty() {
        log(format!("Reopened with their account: {}", done.join(", ")));
    }
    Ok(done)
}

/// From the tray: reopen and say what happened.
pub fn reopen_notify(app: &AppHandle) {
    let body = match reopen(app) {
        Ok(v) if v.is_empty() => tr("Every open window already had its account.", "Todas las ventanas abiertas ya tenían su cuenta.").to_string(),
        Ok(v) => format!("{}: {}", tr("Reopened with their account", "Reabiertos con su cuenta"), v.join(", ")),
        Err(e) => e.0,
    };
    crate::notify::show(app, "Vértice", &body, "folders");
}

/// Sends the current state to the open windows and the tray.
pub fn push_state(app: &AppHandle) -> Value {
    let s = state_for(app);
    let _ = app.emit("state", &s);
    crate::tray::update(app, &s);
    crate::notify::check(app, &s);
    crate::limits::check(app, &s);
    s
}

/// Like push_state, but only when something changed (the poller runs every few seconds).
pub fn push_if_changed(app: &AppHandle, last: &mut String) {
    let s = state_for(app);
    let mut k = s.clone();
    k["generatedAt"] = Value::Null;
    let k = k.to_string();
    if k != *last {
        *last = k;
        let _ = app.emit("state", &s);
        crate::tray::update(app, &s);
        crate::notify::check(app, &s);
        crate::limits::check(app, &s);
    }
}

/// Full refresh, pushing as each stage finishes so the UI fills in progressively.
pub fn refresh_all(app: &AppHandle) -> Value {
    let core = app.state::<std::sync::Arc<Core>>().inner().clone();
    core.refresh_local();
    push_state(app);
    core.refresh_gemini();
    push_state(app);
    core.refresh_usage();
    push_state(app)
}

/// `vertice.exe --reopen <path>` (from the Vértice extension inside a VS Code window that
/// has the wrong account): reopen that folder with its own account.
pub fn reopen_forced(app: &AppHandle, path: &str) {
    let core = app.state::<std::sync::Arc<Core>>();
    let cmd = lock(&core.folders).reopen_forced(path);
    let r = cmd.and_then(|mut c| c.status().map_err(|e| crate::util::AppError(e.to_string())));
    match r {
        Ok(_) => {
            log(format!("Reopened with its account (from VS Code): {path}"));
            core.note_open(path);
        }
        Err(e) => {
            log(format!("Reopen {path}: {}", e.0));
            crate::notify::show(app, tr("Could not reopen with its account", "No se pudo reabrir con su cuenta"), &e.0, "folders");
        }
    }
}

/// `vertice.exe --open <path>` (Explorer menu, Start-menu shortcut): open it in VS Code
/// with its account, telling the user only if something fails.
pub fn open_from_shell(app: &AppHandle, path: &str) {
    let core = app.state::<std::sync::Arc<Core>>();
    let r = lock(&core.folders).open(path);
    match r {
        Err(e) => {
            log(format!("Open {path}: {}", e.0));
            crate::notify::show(app, tr("Could not open in VS Code", "No se pudo abrir en VS Code"), &e.0, "folders");
        }
        Ok(()) => {
            core.note_open(path);
            let issues = core.session_issues(path);
            if !issues.is_empty() {
                crate::notify::show(app, tr("Check the account's sign-in", "Revisa la sesión de la cuenta"), &issues.join("\n"), "accounts");
            }
            push_state(app);
        }
    }
}
