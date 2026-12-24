//! Commands the pages call (typed for them in ui/src/bindings.ts). They are async so they run off the main
//! thread; slow work (disk scans, HTTP, file pickers) goes to the blocking pool.
use std::path::PathBuf;
use std::sync::Arc;

use std::collections::BTreeMap;

use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

use crate::agenda::{Agenda, AgendaAuto};
use crate::agents::AgentsDelta;
use crate::backup::BackupView;
use crate::chat::{Chat, ChatAnswer, ChatArea, ChatBy, ChatView, NoteItem, NoteText};
use crate::cli::{ChatAgent, ChatAgentInfo, ChatModel};
use crate::diag::DiagItem;
use crate::engine::{lock, push_state, refresh_all, AppState, Core};
use crate::folders::{GitInfo, ProjectMemory, Suggestion, View};
use crate::i18n::tr;
use crate::permit::PermitAnswer;
use crate::pinned::ChatLine;
use crate::speech::Speech;
use crate::update::Updates;
use crate::util::{AppError, Result};

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| AppError(e.to_string()))?
}

#[tauri::command]
pub async fn state_get(app: AppHandle) -> Result<AppState> {
    Ok(crate::engine::state_for(&app))
}

#[tauri::command]
pub async fn set_widget(app: AppHandle, on: bool) -> Result<AppState> {
    crate::ui::set_widget(&app, on);
    Ok(crate::engine::state_for(&app))
}

#[tauri::command]
pub async fn refresh(app: AppHandle) -> Result<AppState> {
    blocking(move || {
        crate::signin::forget();
        Ok(refresh_all(&app))
    })
    .await
}

#[tauri::command]
pub async fn set_autostart(app: AppHandle, on: bool) -> Result<AppState> {
    crate::autostart::set(on)?;
    Ok(push_state(&app))
}

#[tauri::command]
pub async fn set_explorer(app: AppHandle, on: bool) -> Result<AppState> {
    crate::shell::set_explorer(on)?;
    Ok(push_state(&app))
}

#[tauri::command]
pub async fn set_start_menu(app: AppHandle, on: bool) -> Result<AppState> {
    lock(&app.state::<Arc<Core>>().folders).set_start_menu(on)?;
    Ok(push_state(&app))
}

#[tauri::command]
pub async fn set_notify(app: AppHandle, on: bool) -> Result<AppState> {
    if let Some(n) = app.try_state::<crate::notify::Notifier>() {
        n.set_enabled(on);
    }
    Ok(push_state(&app))
}

#[tauri::command]
pub async fn set_weekly(app: AppHandle, on: bool) -> Result<AppState> {
    if let Some(n) = app.try_state::<crate::notify::Notifier>() {
        n.set_weekly(on);
    }
    Ok(push_state(&app))
}

/// The notices of the agents that end or wait for the user.
#[tauri::command]
pub async fn set_notify_agents(app: AppHandle, on: bool) -> Result<AppState> {
    if let Some(n) = app.try_state::<crate::notify::Notifier>() {
        n.set_agents(on);
    }
    Ok(push_state(&app))
}

/// The notices of the projects left halfway or whose checks fail.
#[tauri::command]
pub async fn set_notify_projects(app: AppHandle, on: bool) -> Result<AppState> {
    if let Some(n) = app.try_state::<crate::notify::Notifier>() {
        n.set_projects(on);
    }
    Ok(push_state(&app))
}

/// Whether it looks for new versions of Vértice.
#[tauri::command]
pub async fn set_updates(app: AppHandle, on: bool) -> Result<AppState> {
    app.state::<Updates>().set_enabled(on);
    Ok(push_state(&app))
}

/// Looks for a new version now.
#[tauri::command]
pub async fn update_look(app: AppHandle) -> Result<AppState> {
    blocking(move || {
        app.state::<Updates>().look()?;
        Ok(push_state(&app))
    })
    .await
}

// ---------------- log ----------------

#[tauri::command]
pub async fn log_get() -> Result<String> {
    Ok(crate::util::log_tail(400))
}

/// Opens the app's data folder (vertice.log, folders.json…) in the Explorer.
#[tauri::command]
pub async fn data_dir_open(app: AppHandle) -> Result<()> {
    let dir = app.state::<Arc<Core>>().data_dir.clone();
    std::process::Command::new("explorer.exe").arg(dir).spawn().map_err(|e| AppError(e.to_string()))?;
    Ok(())
}

// ---------------- launcher ----------------

#[tauri::command]
pub async fn launcher_close(app: AppHandle) -> Result<()> {
    crate::ui::close_launcher(&app);
    Ok(())
}

/// Closes the box to write something down quickly.
#[tauri::command]
pub async fn quick_close(app: AppHandle) -> Result<()> {
    crate::ui::close_quick(&app);
    Ok(())
}

// ---------------- backup ----------------

fn backup(app: &AppHandle) -> tauri::State<'_, crate::backup::Backup> {
    app.state::<crate::backup::Backup>()
}

#[tauri::command]
pub async fn backup_get(app: AppHandle) -> Result<BackupView> {
    blocking(move || Ok(backup(&app).view())).await
}

#[tauri::command]
pub async fn backup_set(app: AppHandle, dir: Option<String>, auto: bool) -> Result<BackupView> {
    blocking(move || {
        let b = backup(&app);
        b.set(dir.map(PathBuf::from), auto)?;
        b.tick();
        Ok(b.view())
    })
    .await
}

#[tauri::command]
pub async fn backup_pick_dir(app: AppHandle) -> Result<Option<String>> {
    blocking(move || {
        Ok(app
            .dialog()
            .file()
            .set_title(crate::i18n::tr("Folder for the backup (e.g. inside OneDrive or Google Drive)", "Carpeta para la copia (p. ej. dentro de OneDrive o Google Drive)"))
            .blocking_pick_folder()
            .and_then(|p| p.into_path().ok())
            .map(|p| p.display().to_string()))
    })
    .await
}

#[tauri::command]
pub async fn backup_now(app: AppHandle) -> Result<BackupView> {
    blocking(move || {
        let b = backup(&app);
        b.save_now()?;
        Ok(b.view())
    })
    .await
}

/// Restores a saved copy (`file`, or one chosen in a dialog when None).
#[tauri::command]
pub async fn backup_restore(app: AppHandle, file: Option<String>) -> Result<bool> {
    blocking(move || {
        let file = match file {
            Some(f) => PathBuf::from(f),
            None => match app
                .dialog()
                .file()
                .set_title(crate::i18n::tr("Choose a Vértice backup", "Elige una copia de Vértice"))
                .add_filter(crate::i18n::tr("Vértice backup", "Copia de Vértice"), &["json"])
                .blocking_pick_file()
                .and_then(|p| p.into_path().ok())
            {
                Some(f) => f,
                None => return Ok(false),
            },
        };
        let alerts = backup(&app).restore(&file)?;
        if let Some(n) = app.try_state::<crate::notify::Notifier>() {
            n.set_enabled(alerts["off"] != true);
            n.set_weekly(alerts["weekly_off"] != true);
            n.set_agents(alerts["agents_off"] != true);
            n.set_projects(alerts["projects_off"] != true);
        }
        app.state::<Arc<Core>>().reload_folders();
        push_state(&app);
        Ok(true)
    })
    .await
}

#[tauri::command]
pub async fn widget_size(app: AppHandle, w: f64, h: f64, from_right: bool) -> Result<()> {
    crate::ui::fit_widget(&app, w, h, from_right);
    Ok(())
}

#[tauri::command]
pub async fn widget_menu(app: AppHandle) -> Result<()> {
    Ok(crate::ui::widget_menu(&app)?)
}

#[tauri::command]
pub async fn widget_accounts_set(app: AppHandle, accounts: BTreeMap<String, String>) -> Result<()> {
    crate::ui::set_widget_accounts(&app, accounts);
    Ok(())
}

#[tauri::command]
pub async fn open_panel(app: AppHandle) -> Result<()> {
    crate::ui::open_panel(&app);
    Ok(())
}

// ---------------- accounts and folders ----------------

/// What a change to the accounts or the folder list returns: the change's own result and
/// the folder list after it.
#[derive(Serialize, specta::Type)]
pub struct FolderReply<T> {
    pub result: T,
    pub state: View,
}

/// Runs `f` with the folder list locked, then returns the result and the new list.
fn with_folders<T>(core: &Core, f: impl FnOnce(&mut crate::folders::Folders) -> Result<T>) -> Result<FolderReply<T>> {
    let mut folders = lock(&core.folders);
    let result = f(&mut folders)?;
    Ok(FolderReply { result, state: folders.view() })
}

/// Account changes also change what the other pages show: re-read and push.
fn after_accounts(app: &AppHandle) {
    app.state::<Arc<Core>>().refresh_local();
    push_state(app);
}

#[tauri::command]
pub async fn profile_add(app: AppHandle, name: String, claude: bool, codex: bool) -> Result<FolderReply<String>> {
    let r = with_folders(&app.state::<Arc<Core>>(), |f| f.add_profile(&name, claude, codex))?;
    after_accounts(&app);
    Ok(r)
}

#[tauri::command]
pub async fn profile_rename(app: AppHandle, id: String, name: String) -> Result<FolderReply<()>> {
    let r = with_folders(&app.state::<Arc<Core>>(), |f| f.rename_profile(&id, &name))?;
    after_accounts(&app);
    Ok(r)
}

#[tauri::command]
pub async fn profile_tools(app: AppHandle, id: String, claude: bool, codex: bool) -> Result<FolderReply<()>> {
    let r = with_folders(&app.state::<Arc<Core>>(), |f| f.set_profile_tools(&id, claude, codex))?;
    after_accounts(&app);
    Ok(r)
}

#[tauri::command]
pub async fn profile_remove(app: AppHandle, id: String) -> Result<FolderReply<String>> {
    let r = with_folders(&app.state::<Arc<Core>>(), |f| f.remove_profile(&id))?;
    after_accounts(&app);
    Ok(r)
}

/// Opens the account's sign-in place in a new VS Code window (an empty one), so the user
/// can sign in to Claude Code / Codex there once.
#[tauri::command]
pub async fn profile_open(app: AppHandle, id: String) -> Result<FolderReply<()>> {
    blocking(move || with_folders(&app.state::<Arc<Core>>(), |f| f.open_profile(&id))).await
}

#[derive(Serialize, specta::Type)]
pub struct PickedDir {
    pub path: String,
    pub name: String,
    pub workspaces: Vec<String>,
}

/// Lets the user choose a folder and reports any `.code-workspace` files found inside it.
#[tauri::command]
pub async fn folders_pick_dir(app: AppHandle) -> Result<Option<PickedDir>> {
    blocking(move || {
        let Some(p) =
            app.dialog().file().set_title(crate::i18n::tr("Choose a project folder", "Elige la carpeta del proyecto")).blocking_pick_folder().and_then(|f| f.into_path().ok())
        else {
            return Ok(None);
        };
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string());
        let workspaces = crate::folders::find_workspaces_in(&p);
        Ok(Some(PickedDir { path: p.display().to_string(), name, workspaces }))
    })
    .await
}

/// Lets the user browse for a `.code-workspace` file.
#[tauri::command]
pub async fn folders_pick_workspace_file(app: AppHandle) -> Result<Option<String>> {
    blocking(move || {
        Ok(app
            .dialog()
            .file()
            .set_title(crate::i18n::tr("Choose a workspace file", "Elige un archivo .code-workspace"))
            .add_filter(crate::i18n::tr("VS Code workspace", "Workspace de VS Code"), &["code-workspace"])
            .blocking_pick_file()
            .and_then(|f| f.into_path().ok())
            .map(|p| p.display().to_string()))
    })
    .await
}

#[tauri::command]
pub async fn folders_get(core: State<'_, Arc<Core>>) -> Result<View> {
    Ok(lock(&core.folders).view())
}

#[tauri::command]
pub async fn folders_pick(app: AppHandle, kind: String, profile: String) -> Result<FolderReply<usize>> {
    blocking(move || {
        let dialog = app.dialog().file();
        let picked: Vec<PathBuf> = if kind == "workspace" {
            dialog
                .set_title(crate::i18n::tr("Choose one or more workspaces", "Elige uno o varios workspaces"))
                .add_filter(crate::i18n::tr("VS Code workspace", "Workspace de VS Code"), &["code-workspace"])
                .blocking_pick_files()
        } else {
            dialog.set_title(crate::i18n::tr("Choose one or more folders", "Elige una o varias carpetas")).blocking_pick_folders()
        }
        .unwrap_or_default()
        .into_iter()
        .filter_map(|p| p.into_path().ok())
        .collect();
        with_folders(&app.state::<Arc<Core>>(), |f| if picked.is_empty() { Ok(0) } else { f.add(picked, &profile) })
    })
    .await
}

#[tauri::command]
pub async fn folders_set(core: State<'_, Arc<Core>>, path: String, profile: String) -> Result<FolderReply<()>> {
    with_folders(&core, |f| f.set_entry(&path, &profile))
}

#[tauri::command]
pub async fn folders_remove(core: State<'_, Arc<Core>>, path: String) -> Result<FolderReply<()>> {
    with_folders(&core, |f| f.remove(&path))
}

/// Folders from the history (last 30 days) not in the list yet.
#[tauri::command]
pub async fn folders_suggest(app: AppHandle) -> Result<Vec<Suggestion>> {
    blocking(move || {
        let core = app.state::<Arc<Core>>();
        let used = core.recent_projects(30);
        let list = lock(&core.folders).suggestions(&used, 8);
        Ok(list)
    })
    .await
}

/// Adds these folders with this account (from the suggestions).
#[tauri::command]
pub async fn folders_add(app: AppHandle, paths: Vec<String>, profile: String) -> Result<FolderReply<usize>> {
    blocking(move || with_folders(&app.state::<Arc<Core>>(), |f| f.add(paths.into_iter().map(PathBuf::from).collect(), &profile))).await
}

/// Branch and pending changes of each added folder that is a git repository.
#[tauri::command]
pub async fn folders_git(app: AppHandle) -> Result<BTreeMap<String, GitInfo>> {
    blocking(move || {
        // Copy the list out so git runs without holding the lock.
        let entries = { lock(&app.state::<Arc<Core>>().folders).clone_for_git() };
        Ok(entries.git_status())
    })
    .await
}

/// Reopens with their account the added folders VS Code has open without it.
#[tauri::command]
pub async fn folders_reopen(app: AppHandle) -> Result<Vec<String>> {
    blocking(move || crate::engine::reopen(&app)).await
}

#[tauri::command]
pub async fn folders_open(app: AppHandle, path: String) -> Result<FolderReply<()>> {
    blocking(move || {
        let core = app.state::<Arc<Core>>();
        let r = with_folders(&core, |f| f.open(&path));
        match &r {
            Err(e) => crate::util::log(format!("Open {path}: {e}")),
            Ok(_) => {
                core.note_open(&path);
                push_state(&app); // the tray's "Recent" list
            }
        }
        r
    })
    .await
}

/// A terminal in `path` with the account of its project.
#[tauri::command]
pub async fn folders_terminal(app: AppHandle, path: String) -> Result<()> {
    blocking(move || {
        let r = lock(&app.state::<Arc<Core>>().folders).open_terminal(&path);
        if let Err(e) = &r {
            crate::util::log(format!("Terminal {path}: {e}"));
        }
        r
    })
    .await
}

/// Problems with the sign-in of the account that would open `path` (empty: none).
#[tauri::command]
pub async fn folders_check(app: AppHandle, path: String) -> Result<Vec<String>> {
    blocking(move || Ok(app.state::<Arc<Core>>().session_issues(&path))).await
}

/// What each added folder loads with every message (CLAUDE.md, memory, AGENTS.md).
#[tauri::command]
pub async fn folders_memory(app: AppHandle) -> Result<BTreeMap<String, ProjectMemory>> {
    blocking(move || {
        let f = { lock(&app.state::<Arc<Core>>().folders).clone_for_git() };
        Ok(f.memory())
    })
    .await
}

/// Monthly price of a sign-in place's plan (None clears it).
#[tauri::command]
pub async fn plan_set(app: AppHandle, id: String, tool: String, usd: Option<f64>) -> Result<FolderReply<()>> {
    blocking(move || with_folders(&app.state::<Arc<Core>>(), |f| f.set_plan(&id, &tool, usd))).await
}

/// What the agents did since the page last asked (see agents.rs). `epoch` and `since` are the
/// ones of the previous answer, 0 the first time; `hours` is how far back to look.
#[tauri::command]
pub async fn agents_poll(app: AppHandle, epoch: i64, since: i64, hours: u32) -> Result<AgentsDelta> {
    blocking(move || Ok(app.state::<crate::agents::Agents>().poll(epoch, since, hours))).await
}

/// An image a transcript mentions, as a `data:` URL.
#[tauri::command]
pub async fn agents_image(app: AppHandle, id: String) -> Result<String> {
    blocking(move || app.state::<crate::agents::Agents>().image(&id)).await
}

/// The Agents view was closed: forget what was read.
#[tauri::command]
pub async fn agents_stop(app: AppHandle) -> Result<()> {
    app.state::<crate::agents::Agents>().stop();
    Ok(())
}

// ---------------- chat (chat.rs) ----------------

/// Opens the chat next to the widget; with `toggle`, minimizes it if it is on screen.
#[tauri::command]
pub async fn chat_open(app: AppHandle, toggle: bool) -> Result<()> {
    crate::ui::open_chat(&app, toggle);
    Ok(())
}

/// Opens the panel where the chat is set up.
#[tauri::command]
pub async fn chat_settings(app: AppHandle) -> Result<()> {
    crate::ui::open_panel_at(&app, Some("settings|settings:chat"));
    Ok(())
}

#[tauri::command]
pub async fn chat_close(app: AppHandle) -> Result<()> {
    crate::ui::close_chat(&app);
    Ok(())
}

/// Hides the chat as it is until it is opened again.
#[tauri::command]
pub async fn chat_minimize(app: AppHandle) -> Result<()> {
    crate::ui::minimize_chat(&app);
    Ok(())
}

/// The agents the chat can use and whether each one is installed.
#[tauri::command]
pub async fn chat_agents() -> Result<Vec<ChatAgentInfo>> {
    blocking(|| Ok(crate::cli::agents())).await
}

#[tauri::command]
pub async fn chat_models(agent: ChatAgent) -> Result<Vec<ChatModel>> {
    blocking(move || Ok(crate::cli::models(agent))).await
}

/// Runs `f` and returns how the chat is after it. The other windows get it too: the chat
/// follows what is chosen in Settings.
async fn with_chat(app: AppHandle, f: impl FnOnce(&AppHandle, &Chat) -> Result<()> + Send + 'static) -> Result<ChatView> {
    blocking(move || {
        let chat = app.state::<Chat>();
        f(&app, &chat)?;
        chat.push(&app);
        Ok(chat.view(&app))
    })
    .await
}

#[tauri::command]
pub async fn chat_get(app: AppHandle) -> Result<ChatView> {
    blocking(move || Ok(app.state::<Chat>().view(&app))).await
}

/// Sends a message; how it goes arrives with the `chat` and `chat-live` events. `lines`: the
/// ones of an earlier answer it is about. `images`: the ones pasted in it, as `data:` URLs.
#[tauri::command]
pub async fn chat_send(app: AppHandle, by: ChatBy, text: String, lines: Vec<ChatLine>, images: Vec<String>) -> Result<ChatView> {
    with_chat(app, move |app, c| c.send(app, by, &text, lines, images)).await
}

/// An image of a message, by its name, as a `data:` URL.
#[tauri::command]
pub async fn chat_image(app: AppHandle, name: String) -> Result<String> {
    blocking(move || app.state::<Chat>().image(&name)).await
}

/// Keeps an answer in view while the conversation goes on; none with `null`.
#[tauri::command]
pub async fn chat_pin(app: AppHandle, id: Option<i64>) -> Result<ChatView> {
    with_chat(app, move |_, c| c.pin(id)).await
}

/// Turns recordings into text and files what they say.
#[tauri::command]
pub async fn chat_audio(app: AppHandle, by: ChatBy, paths: Vec<String>) -> Result<ChatView> {
    with_chat(app, move |app, c| c.audio(app, by, paths.into_iter().map(PathBuf::from).collect())).await
}

/// Lets the user choose the recordings.
#[tauri::command]
pub async fn chat_pick_audio(app: AppHandle) -> Result<Vec<String>> {
    blocking(move || {
        let picked = app
            .dialog()
            .file()
            .set_title(tr("Choose one or more recordings", "Elige una o varias grabaciones"))
            .add_filter(tr("Recordings", "Grabaciones"), &crate::speech::AUDIO)
            .blocking_pick_files();
        Ok(picked.unwrap_or_default().into_iter().filter_map(|p| p.into_path().ok()).map(|p| p.display().to_string()).collect())
    })
    .await
}

/// Forgets the recordings waiting for something to transcribe them with.
#[tauri::command]
pub async fn chat_drop_waiting(app: AppHandle) -> Result<ChatView> {
    with_chat(app, |_, c| c.drop_waiting()).await
}

/// The user is done with their notes: asks what was left for the end.
#[tauri::command]
pub async fn chat_finish(app: AppHandle) -> Result<ChatView> {
    with_chat(app, |_, c| c.finish()).await
}

/// The answers to those questions. `leave`: the ones without an answer, for another time.
#[tauri::command]
pub async fn chat_answer(app: AppHandle, by: ChatBy, answers: Vec<ChatAnswer>, leave: bool) -> Result<ChatView> {
    with_chat(app, move |app, c| c.answer(app, by, answers, leave)).await
}

#[tauri::command]
pub async fn chat_retry(app: AppHandle, by: ChatBy, id: i64) -> Result<ChatView> {
    with_chat(app, move |app, c| c.retry(app, by, id)).await
}

#[tauri::command]
pub async fn chat_stop(app: AppHandle) -> Result<()> {
    blocking(move || {
        app.state::<Chat>().stop();
        Ok(())
    })
    .await
}

/// What the user says to what the agent asks for (`ChatView::permit`).
#[tauri::command]
pub async fn chat_permit(app: AppHandle, id: i64, answer: PermitAnswer) -> Result<ChatView> {
    with_chat(app, move |_, c| {
        c.permit(id, answer);
        Ok(())
    })
    .await
}

/// Leaves the notes as they were before the changes of a message.
#[tauri::command]
pub async fn chat_undo(app: AppHandle, id: i64) -> Result<ChatView> {
    with_chat(app, move |app, c| c.undo(&app.state::<Agenda>(), id)).await
}

/// Empties the conversation; the notes stay.
#[tauri::command]
pub async fn chat_clear(app: AppHandle) -> Result<ChatView> {
    with_chat(app, |_, c| c.clear()).await
}

/// Opens a web address in the browser.
#[tauri::command]
pub async fn link_open(url: String) -> Result<()> {
    crate::chat::open_link(&url)
}

/// Turns into text what the user has just said to the microphone, for the box. `audio`: a
/// recording in base64.
#[tauri::command]
pub async fn chat_dictate(app: AppHandle, audio: String) -> Result<String> {
    blocking(move || app.state::<Chat>().dictate(&app, &audio)).await
}

/// The user begins to dictate (`on`), so what listens gets ready, or drops it.
#[tauri::command]
pub async fn chat_listen(app: AppHandle, on: bool) -> Result<()> {
    blocking(move || app.state::<Chat>().dictating(&app, on)).await
}

// ---------------- the agenda (agenda.rs) ----------------

/// A reminder that has rung is done or, with `minutes`, rings again later (0: tomorrow).
#[tauri::command]
pub async fn agenda_seen(app: AppHandle, id: i64, minutes: Option<u32>) -> Result<ChatView> {
    with_chat(app, move |app, _| {
        app.state::<Agenda>().seen(id, minutes);
        push_state(app);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn agenda_remove(app: AppHandle, id: i64) -> Result<ChatView> {
    with_chat(app, move |app, _| {
        app.state::<Agenda>().remove(id);
        Ok(())
    })
    .await
}

/// Turns the summary of the morning or of the week on or off. `by`: who answers it.
#[tauri::command]
pub async fn agenda_auto(app: AppHandle, by: ChatBy, auto: AgendaAuto) -> Result<ChatView> {
    with_chat(app, move |app, _| {
        let agenda = app.state::<Agenda>();
        agenda.set_auto(&auto)?;
        agenda.set_by(&by);
        Ok(())
    })
    .await
}

/// How the user groups their projects, which only the pages know.
#[tauri::command]
pub async fn agenda_groups(app: AppHandle, groups: Vec<ChatArea>) -> Result<()> {
    app.state::<Agenda>().set_groups(groups);
    Ok(())
}

// ---------------- what the chat is set up with ----------------

/// Keeps the notes in one of the folders found on this computer.
#[tauri::command]
pub async fn notes_place(app: AppHandle, path: String) -> Result<ChatView> {
    with_chat(app, move |app, c| {
        if !c.view(app).found.iter().any(|f| f.path == path) {
            crate::bail!("{}", tr("Choose a folder", "Elige una carpeta"));
        }
        c.set_place(&PathBuf::from(path))
    })
    .await
}

/// Lets the user choose the folder of their notes.
#[tauri::command]
pub async fn notes_pick_place(app: AppHandle) -> Result<ChatView> {
    with_chat(app, |app, c| {
        let picked = app.dialog().file().set_title(tr("Folder where you keep your notes", "Carpeta donde guardas tus notas")).blocking_pick_folder();
        match picked.and_then(|p| p.into_path().ok()) {
            Some(p) => c.set_place(&p),
            None => Ok(()),
        }
    })
    .await
}

/// Makes a folder for the notes in the user's Documents.
#[tauri::command]
pub async fn notes_new_place(app: AppHandle) -> Result<ChatView> {
    with_chat(app, |app, c| c.new_place(&app.path().document_dir().map_err(|e| e.to_string())?)).await
}

/// Every note, the latest changed first.
#[tauri::command]
pub async fn note_list(app: AppHandle) -> Result<Vec<NoteItem>> {
    blocking(move || app.state::<Chat>().note_list()).await
}

/// A note by its path or its name, to read it in the chat window.
#[tauri::command]
pub async fn note_read(app: AppHandle, name: String) -> Result<NoteText> {
    blocking(move || app.state::<Chat>().note_read(&name)).await
}

/// Writes a note changed there. `was`: its text when it was opened; if it is another one now,
/// nothing is written.
#[tauri::command]
pub async fn note_save(app: AppHandle, path: String, text: String, was: String) -> Result<NoteText> {
    blocking(move || app.state::<Chat>().note_save(&path, &text, &was)).await
}

/// Opens a note in its own app, or the folder of the notes with "".
#[tauri::command]
pub async fn note_open(app: AppHandle, file: String) -> Result<()> {
    blocking(move || app.state::<Chat>().open_note(&file)).await
}

/// Installs an option to turn recordings into text; how it goes arrives with the `chat` event.
#[tauri::command]
pub async fn speech_install(app: AppHandle, id: String) -> Result<ChatView> {
    with_chat(app, move |app, _| {
        let app = app.clone();
        std::thread::spawn(move || {
            let chat = app.state::<Chat>();
            // What went wrong is in the view.
            if app.state::<Speech>().install(&id, &|| chat.push(&app)).is_ok() {
                let _ = chat.go_on(&app);
                chat.push(&app);
            }
        });
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn speech_cancel(app: AppHandle) -> Result<ChatView> {
    with_chat(app, |app, _| {
        app.state::<Speech>().cancel();
        Ok(())
    })
    .await
}

/// Deletes what was installed to turn recordings into text.
#[tauri::command]
pub async fn speech_remove(app: AppHandle) -> Result<ChatView> {
    with_chat(app, |app, _| app.state::<Speech>().remove()).await
}

/// Checks that what Vértice depends on is in place.
#[tauri::command]
pub async fn diagnose(app: AppHandle) -> Result<Vec<DiagItem>> {
    blocking(move || Ok(crate::diag::run(&app))).await
}

/// The programs Vértice works with, for the start guide.
#[tauri::command]
pub async fn programs_check() -> Result<Vec<DiagItem>> {
    blocking(|| Ok(crate::diag::programs())).await
}

/// Opens the page to get a program: "vscode", "claude" or "codex".
#[tauri::command]
pub async fn program_get(id: String) -> Result<()> {
    blocking(move || crate::diag::get(&id)).await
}

/// Opens the Windows variables of the user, to remove a key from them.
#[tauri::command]
pub async fn windows_vars_open() -> Result<()> {
    std::process::Command::new("rundll32.exe").args(["sysdm.cpl,EditEnvironmentVariables"]).spawn()?;
    Ok(())
}

/// Opens the settings file of the account's Claude Code, for the user to write an API key in it.
#[tauri::command]
pub async fn account_key_file(app: AppHandle, id: String) -> Result<()> {
    blocking(move || {
        let places = lock(&app.state::<Arc<Core>>().folders).places();
        let place = places.iter().find(|p| p.id == id && p.own_claude).ok_or(tr("That account does not exist", "Esa cuenta no existe"))?;
        crate::signin::open_key_file(&place.claude_dir)
    })
    .await
}

/// Installs the VS Code extension this build carries, in every profile (System check).
#[tauri::command]
pub async fn extension_install() -> Result<()> {
    blocking(crate::setup::install_extension).await
}

/// Interface language ("en" or "es"): the tray, notifications and messages follow it, and the
/// pages get it in the state as `lang`.
#[tauri::command]
pub async fn set_language(app: AppHandle, lang: String) -> Result<AppState> {
    crate::i18n::set(&lang);
    blocking(move || {
        lock(&app.state::<Arc<Core>>().folders).setup_shell();
        Ok(refresh_all(&app))
    })
    .await
}
