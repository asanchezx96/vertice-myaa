//! Application state and the operations shared by the UI commands, the tray and the
//! background poller. Each lock is taken on its own (never two at once), except
//! `folders` → `local` and `usage` → `chat_usage` in `state()`.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Manager};
use tauri_specta::Event;

use crate::accounts::{claude_info, codex_info, ToolInfo};
use crate::folders::Folders;
use crate::i18n::{es, tr};
use crate::limits::LimitStat;
use crate::pricing::PriceTable;
use crate::providers::{gemini, LimitWindow, Live};
use crate::signin::SignIn;
use crate::update::Update;
use crate::usage::{Agg, ChatUsage, Counts, Summary, UsageScanner};
use crate::util::{log, now_ms, Result};

pub const HOTKEY_LABEL: &str = "Control+Alt+U";
pub const LAUNCHER_HOTKEY_LABEL: &str = "Control+Alt+P";
pub const QUICK_HOTKEY_LABEL: &str = "Control+Alt+J";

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
    pub chat_usage: Mutex<ChatUsage>,
    pub local: Mutex<LocalState>,
}

/// A poisoned lock only means another thread panicked mid-update; the data is still the
/// best we have, so keep going instead of taking the whole app down.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------- what the pages get (see ui/src/bindings.ts) ----------------

/// Everything the panel, the widget, the launcher and the tray show. Sent by `state_get`,
/// returned by every command that changes it, and pushed with the `state` event.
#[derive(Serialize, specta::Type, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct AppState {
    pub generated_at: i64,
    pub last_scan_at: i64,
    /// History that could not be read, by tool.
    pub usage_errors: BTreeMap<String, String>,
    /// Each account (the normal one first) with its Claude and Codex info.
    pub accounts: Vec<Account>,
    pub providers: Providers,
    /// Token history; None until the first scan finishes.
    pub usage: Option<Summary>,
    /// What the chat has spent, by tool. Not in `usage`, except Gemini's, which leaves a history.
    pub chat_usage: BTreeMap<String, Agg>,
    pub autostart: bool,
    /// Interface language: "en" or "es".
    pub lang: String,
    pub explorer: bool,
    pub start_menu: bool,
    pub hotkey: String,
    pub launcher_hotkey: String,
    pub quick_hotkey: String,
    pub prices: PriceTable,
    pub widget: bool,
    pub notify: bool,
    pub weekly: bool,
    /// What the watcher tells of the agents and of the projects.
    pub notify_agents: bool,
    pub notify_projects: bool,
    /// Reminders that have rung and are still to be done.
    pub due: u32,
    /// By "tool|account id".
    pub limit_stats: BTreeMap<String, LimitStat>,
    pub stale_days: i64,
    /// Last projects opened that still exist, newest first.
    pub recent: Vec<Recent>,
    /// The version running, whether it looks for new ones, and the newer one there is.
    pub version: String,
    pub updates: bool,
    pub update: Option<Update>,
    /// The last look for a new version went well: without it, that there is none is not known.
    pub update_checked: bool,
    /// The Windows variable with a key that Claude Code uses in every account, if there is one.
    pub windows_key: Option<String>,
}

#[derive(Serialize, specta::Type, Clone)]
pub struct Account {
    /// "" for the normal account.
    pub id: String,
    pub name: String,
    pub normal: bool,
    pub claude: ToolView,
    pub codex: ToolView,
}

/// What a tool wrote about one account's sign-in place.
#[derive(Serialize, specta::Type, Clone)]
pub struct ToolView {
    #[serde(flatten)]
    pub info: ToolInfo,
    /// The account has its own sign-in place for this tool (otherwise it uses the normal one).
    pub own: bool,
}

#[derive(Serialize, specta::Type, Clone, Default)]
pub struct Providers {
    pub claude: Provider,
    pub codex: Provider,
    pub gemini: Provider,
}

/// One entry per distinct sign-in place of a tool; the most recently used is `active`
/// (the widget and the tray show that one).
#[derive(Serialize, specta::Type, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Provider {
    pub name: String,
    pub profiles: Vec<ProviderProfile>,
    /// Why the live quota could not be read (Gemini only).
    pub live_error: Option<String>,
}

#[derive(Serialize, specta::Type, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ProviderProfile {
    pub id: String,
    pub label: String,
    pub email: Option<String>,
    pub plan: Option<String>,
    pub signed_in: bool,
    pub sign_in: SignIn,
    pub active: bool,
    pub live: ProfileLive,
}

#[derive(Serialize, specta::Type, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ProfileLive {
    pub windows: Vec<LimitWindow>,
    /// Extra lines the tool reports (Gemini model quotas).
    pub extra: Vec<String>,
    pub fetched_at: Option<i64>,
}

#[derive(Serialize, specta::Type, Clone)]
pub struct Recent {
    pub path: String,
    pub name: String,
}

fn tool_view(info: Option<&ToolInfo>, own: bool) -> ToolView {
    ToolView { info: info.cloned().unwrap_or_default(), own }
}

/// Marks the most recently read profile as the active one.
fn provider(name: &str, mut profiles: Vec<ProviderProfile>, live_error: Option<String>) -> Provider {
    let newest = profiles.iter().enumerate().max_by_key(|(_, p)| p.live.fetched_at.unwrap_or(0)).map(|(i, _)| i);
    for (i, p) in profiles.iter_mut().enumerate() {
        p.active = Some(i) == newest;
    }
    Provider { name: name.into(), profiles, live_error }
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
            chat_usage: Mutex::new(ChatUsage::load(data_dir.join("chat-usage.json"))),
            local: Mutex::new(LocalState::default()),
        })
    }

    /// Everything the panel, the widget and the tray show.
    ///  - `accounts`: each account (normal first) with its Claude and Codex info;
    ///  - `providers.<tool>.profiles`: one entry per distinct sign-in place of that tool,
    ///    the most recently used marked `active` (the widget and the tray show that one).
    pub fn state(&self) -> AppState {
        let places = lock(&self.folders).places();
        let local = lock(&self.local);
        let mut accounts = Vec::new();
        let mut per_tool: [Vec<ProviderProfile>; 2] = [Vec::new(), Vec::new()];
        for pl in &places {
            let c = local.claude.get(&pl.id);
            let x = local.codex.get(&pl.id);
            accounts.push(Account { id: pl.id.clone(), name: pl.name.clone(), normal: pl.id.is_empty(), claude: tool_view(c, pl.own_claude), codex: tool_view(x, pl.own_codex) });
            for (i, (own, info)) in [(pl.own_claude, c), (pl.own_codex, x)].into_iter().enumerate() {
                let Some(info) = info.filter(|_| own) else { continue };
                per_tool[i].push(ProviderProfile {
                    id: pl.id.clone(),
                    label: pl.name.clone(),
                    email: Some(info.email.clone()),
                    plan: Some(info.plan.clone()),
                    signed_in: info.signed_in,
                    sign_in: info.sign_in,
                    active: false,
                    live: ProfileLive { windows: info.windows.clone(), extra: Vec::new(), fetched_at: info.fetched_at },
                });
            }
        }
        let [claude, codex] = per_tool;
        let gemini: Vec<ProviderProfile> = local
            .gemini
            .iter()
            .map(|(l, at)| ProviderProfile {
                id: "gemini".into(),
                label: String::new(),
                email: l.email.clone(),
                plan: l.plan.clone(),
                signed_in: true,
                sign_in: SignIn::Plan,
                active: true,
                live: ProfileLive { windows: l.windows.clone(), extra: l.extra.clone(), fetched_at: Some(*at) },
            })
            .collect();
        let providers =
            Providers { claude: provider("Claude", claude, None), codex: provider("Codex", codex, None), gemini: provider("Gemini", gemini, local.gemini_error.clone()) };
        drop(local);
        let usage = lock(&self.usage);
        AppState {
            generated_at: now_ms(),
            last_scan_at: usage.last_scan,
            usage_errors: usage.errors.clone(),
            accounts,
            providers,
            usage: usage.summary.clone(),
            chat_usage: lock(&self.chat_usage).all(),
            autostart: crate::autostart::enabled(),
            lang: crate::i18n::lang().into(),
            explorer: crate::shell::explorer_enabled(),
            start_menu: lock(&self.folders).start_menu(),
            hotkey: HOTKEY_LABEL.into(),
            launcher_hotkey: LAUNCHER_HOTKEY_LABEL.into(),
            quick_hotkey: QUICK_HOTKEY_LABEL.into(),
            prices: crate::pricing::table().clone(),
            stale_days: STALE_DAYS,
            version: crate::update::CURRENT.into(),
            windows_key: crate::signin::windows_key().map(Into::into),
            ..AppState::default()
        }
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
        let codex = places.iter().map(|pl| (pl.id.clone(), codex_info(&pl.codex_dir))).collect();
        // All at once: Claude Code may have to be asked how it is signed in (signin.rs).
        let dirs: BTreeSet<&PathBuf> = places.iter().map(|pl| &pl.claude_dir).collect();
        let read: HashMap<&PathBuf, ToolInfo> = std::thread::scope(|s| {
            let jobs: Vec<_> = dirs.into_iter().map(|d| (d, s.spawn(|| claude_info(d)))).collect();
            jobs.into_iter().map(|(d, j)| (d, j.join().unwrap_or_default())).collect()
        });
        let claude = places.iter().map(|pl| (pl.id.clone(), read.get(&pl.claude_dir).cloned().unwrap_or_default())).collect();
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

    /// Adds what an answer of the chat has spent today.
    pub fn chat_spent(&self, tool: &str, model: &str, c: &Counts) {
        lock(&self.chat_usage).add(tool, &crate::util::day_of_ms(now_ms()).unwrap_or_default(), model, c);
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

/// State plus what only the app handle knows (whether the widget is shown…).
pub fn state_for(app: &AppHandle) -> AppState {
    let core = app.state::<std::sync::Arc<Core>>();
    let mut s = core.state();
    let notifier = app.try_state::<crate::notify::Notifier>();
    s.widget = crate::ui::widget_visible(app);
    (s.updates, s.update, s.update_checked) = crate::update::state(app);
    s.notify = notifier.as_ref().is_some_and(|n| n.enabled());
    s.weekly = notifier.as_ref().is_some_and(|n| n.weekly_enabled());
    s.notify_agents = notifier.as_ref().is_some_and(|n| n.agents_enabled());
    s.notify_projects = notifier.as_ref().is_some_and(|n| n.projects_enabled());
    s.due = app.try_state::<crate::agenda::Agenda>().map_or(0, |a| a.due().len() as u32);
    s.limit_stats = app.try_state::<crate::limits::Limits>().map(|l| l.stats()).unwrap_or_default();
    s.recent = lock(&core.recent)
        .iter()
        .filter(|p| std::path::Path::new(p).exists())
        .take(5)
        .map(|p| Recent {
            path: p.clone(),
            name: std::path::Path::new(p).file_name().map(|n| n.to_string_lossy().trim_end_matches(".code-workspace").to_string()).unwrap_or_else(|| p.clone()),
        })
        .collect();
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

/// Sends a state to the open windows, the tray, the alerts and the limit history. The tray
/// and the alerts read it as JSON (their tests build states by hand).
fn send(app: &AppHandle, s: &AppState, json: &Value) {
    let _ = StateEvent(s.clone()).emit(app);
    crate::tray::update(app, json);
    crate::notify::check(app, json);
    crate::limits::check(app, json);
}

/// Sends the current state to the open windows and the tray.
pub fn push_state(app: &AppHandle) -> AppState {
    let s = state_for(app);
    send(app, &s, &serde_json::to_value(&s).unwrap_or(Value::Null));
    s
}

/// Like push_state, but only when something changed (the poller runs every few seconds).
pub fn push_if_changed(app: &AppHandle, last: &mut String) {
    let s = state_for(app);
    let mut json = serde_json::to_value(&s).unwrap_or(Value::Null);
    let at = json["generatedAt"].take();
    let key = json.to_string();
    if key != *last {
        *last = key;
        json["generatedAt"] = at;
        send(app, &s, &json);
    }
}

/// The `state` event: the new state, pushed to every window.
#[derive(Serialize, specta::Type, Clone, tauri_specta::Event)]
#[tauri_specta(event_name = "state")]
pub struct StateEvent(pub AppState);

/// Full refresh, pushing as each stage finishes so the UI fills in progressively.
pub fn refresh_all(app: &AppHandle) -> AppState {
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
