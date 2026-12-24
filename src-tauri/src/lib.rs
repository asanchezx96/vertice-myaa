//! Vértice: tray app with token usage and plan limits for Claude Code, Codex and Gemini
//! (Antigravity), and opening folders in VS Code with the account chosen for each one.
//! It never reads, copies or keeps logins: every account signs in inside its own tool, and
//! the limits are read from what the tools themselves write (see accounts.rs).
//!
//! Layout: `accounts` + `providers` (limits) and `usage` (history scanners), `folders`
//! (accounts and folders) → `engine` (state + refresh) → `commands` / `tray` / `ui`.
//! `agents` stands apart: the live view of the conversations, read only while it is open.
//! So does `chat`: the conversation of the widget's chat window with the installed agents (`cli`),
//! about the projects (`context`) and the user's notes: `notebook` is their folder, `filing` what
//! is written there, `pinned` the answer kept in view and `speech` turns recordings into text.
//! `watch` is what goes on by itself: `agenda` (reminders and planned tasks), `turns` (the agents
//! that end or wait) and `repos` (what was left halfway); `activity` is what the user did.
mod accounts;
mod activity;
mod agenda;
mod agents;
mod autostart;
mod backup;
mod chat;
mod cli;
mod commands;
mod context;
mod diag;
mod engine;
mod filing;
mod folders;
mod i18n;
mod limits;
mod machine;
mod notebook;
mod notify;
mod paths;
mod permit;
mod pinned;
mod pricing;
mod providers;
mod repos;
mod rpc;
mod setup;
mod shell;
mod signin;
mod speech;
mod tray;
mod turns;
mod ui;
mod update;
mod usage;
mod util;
mod watch;
#[cfg(windows)]
mod win;

use std::sync::Arc;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, RunEvent};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use crate::engine::Core;

const LOCAL_EVERY: Duration = Duration::from_secs(20);
const GEMINI_EVERY: Duration = Duration::from_secs(3 * 60);
const SCAN_EVERY: Duration = Duration::from_secs(2 * 60);

/// Background poller: what Claude Code / Codex wrote (local files, cheap) every 20 s,
/// Gemini quotas every 3 min, history every 2 min; the automatic config backup checks
/// for changes on each pass.
fn poll(app: AppHandle) {
    let core: Arc<Core> = app.state::<Arc<Core>>().inner().clone();
    crate::engine::refresh_all(&app);
    let (mut last_gemini, mut last_scan) = (Instant::now(), Instant::now());
    let mut last = String::new();
    loop {
        std::thread::sleep(LOCAL_EVERY);
        core.refresh_local();
        if last_gemini.elapsed() >= GEMINI_EVERY {
            last_gemini = Instant::now();
            core.refresh_gemini();
        }
        if last_scan.elapsed() >= SCAN_EVERY {
            last_scan = Instant::now();
            core.refresh_usage();
        }
        engine::push_if_changed(&app, &mut last);
        app.state::<backup::Backup>().tick();
        app.state::<update::Updates>().tick(&app);
        app.state::<agents::Agents>().gc();
    }
}

/// The commands and events the pages use. Their TypeScript types are generated from here
/// into ui/src/bindings.ts by `cargo test export_bindings` (CI checks the file is current).
fn specta_builder() -> tauri_specta::Builder<tauri::Wry> {
    use commands::*;
    tauri_specta::Builder::<tauri::Wry>::new()
        .commands(tauri_specta::collect_commands![
            state_get,
            refresh,
            set_autostart,
            set_explorer,
            set_start_menu,
            set_widget,
            set_notify,
            set_weekly,
            set_notify_agents,
            set_notify_projects,
            set_updates,
            update_look,
            set_language,
            log_get,
            data_dir_open,
            launcher_close,
            quick_close,
            backup_get,
            backup_set,
            backup_pick_dir,
            backup_now,
            backup_restore,
            widget_size,
            widget_menu,
            widget_accounts_set,
            open_panel,
            folders_get,
            folders_pick,
            folders_pick_dir,
            folders_pick_workspace_file,
            folders_set,
            folders_remove,
            folders_open,
            folders_terminal,
            folders_reopen,
            folders_check,
            folders_suggest,
            folders_add,
            folders_git,
            folders_memory,
            profile_add,
            profile_rename,
            profile_tools,
            profile_remove,
            profile_open,
            plan_set,
            diagnose,
            programs_check,
            program_get,
            windows_vars_open,
            account_key_file,
            extension_install,
            agents_poll,
            agents_image,
            agents_stop,
            chat_open,
            chat_close,
            chat_minimize,
            chat_settings,
            chat_agents,
            chat_models,
            chat_get,
            chat_send,
            chat_image,
            chat_pin,
            chat_audio,
            chat_pick_audio,
            chat_drop_waiting,
            chat_finish,
            chat_answer,
            chat_retry,
            chat_stop,
            chat_permit,
            chat_undo,
            chat_clear,
            chat_dictate,
            chat_listen,
            agenda_seen,
            agenda_remove,
            agenda_auto,
            agenda_groups,
            link_open,
            notes_place,
            notes_pick_place,
            notes_new_place,
            note_list,
            note_read,
            note_save,
            note_open,
            speech_install,
            speech_cancel,
            speech_remove,
        ])
        .events(tauri_specta::collect_events![engine::StateEvent, ui::GotoEvent, chat::ChatEvent, chat::ChatLive])
        // Every integer sent is a count or a time in ms: far below 2^53.
        .dangerously_cast_bigints_to_number()
        // Every type goes one way (Rust → page), so one shape per type is enough.
        .disable_serde_phases()
}

pub fn run() {
    let args: Vec<String> = std::env::args().collect();
    // A copy started from anywhere but its install folder installs itself and leaves.
    if setup::self_install(&args) {
        return;
    }
    let hidden = args.iter().any(|a| a == "--hidden" || a == "--widget");
    let force_widget = args.iter().any(|a| a == "--widget");
    // --open <path>: from the Explorer menu or a Start-menu shortcut (see shell.rs).
    let open_arg = |argv: &[String]| argv.iter().position(|a| a == "--open").and_then(|i| argv.get(i + 1)).cloned();
    let open_now = open_arg(&args);
    // --reopen <path>: from the Vértice extension, in a VS Code window with the wrong account
    // (--reabrir is the name used by extensions installed before 2.1).
    let reopen_arg = |argv: &[String]| argv.iter().position(|a| a == "--reopen" || a == "--reabrir").and_then(|i| argv.get(i + 1)).cloned();
    let reopen_now = reopen_arg(&args);
    let hidden = hidden || reopen_now.is_some();

    let specta = specta_builder();
    let app = tauri::Builder::default()
        // Must be first: a second launch only wakes the running instance.
        .plugin(tauri_plugin_single_instance::init(move |app, argv, _| {
            if let Some(path) = open_arg(&argv) {
                let app = app.clone();
                std::thread::spawn(move || engine::open_from_shell(&app, &path));
            } else if let Some(path) = reopen_arg(&argv) {
                let app = app.clone();
                std::thread::spawn(move || engine::reopen_forced(&app, &path));
            } else if argv.iter().any(|a| a == "--widget") {
                ui::set_widget(app, true);
            } else {
                ui::open_panel(app);
            }
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, e| {
                    if e.state() == ShortcutState::Pressed {
                        if shortcut.matches(Modifiers::CONTROL | Modifiers::ALT, Code::KeyP) {
                            ui::toggle_launcher(app);
                        } else if shortcut.matches(Modifiers::CONTROL | Modifiers::ALT, Code::KeyJ) {
                            ui::toggle_quick(app);
                        } else {
                            ui::toggle_panel(app);
                        }
                    }
                })
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(specta.invoke_handler())
        .setup(move |app| {
            specta.mount_events(app)?;
            let data_dir = app.path().app_data_dir()?;
            util::log_init(&data_dir);
            util::migrate_data_files(&data_dir);
            i18n::init(&data_dir);
            let core = Arc::new(Core::new(data_dir.clone()).map_err(|e| e.0)?);
            app.manage(core.clone());
            // The app was not running: just open the project and leave.
            if let Some(path) = open_now.clone() {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    engine::open_from_shell(&handle, &path);
                    std::thread::sleep(Duration::from_secs(2)); // let a failure notice show
                    handle.exit(0);
                });
                return Ok(());
            }
            engine::lock(&core.folders).setup_shell();
            app.manage(ui::WidgetState::load(&data_dir));
            app.manage(notify::Notifier::load(&data_dir));
            app.manage(backup::Backup::load(&data_dir));
            app.manage(limits::Limits::load(&data_dir));
            app.manage(update::Updates::load(&data_dir));
            app.manage(agents::Agents::default());
            app.manage(chat::Chat::load(&data_dir));
            app.manage(agenda::Agenda::load(&data_dir));
            app.manage(speech::Speech::new(&app.path().app_local_data_dir()?));
            notify::on_click(app.handle());
            util::log(format!("Vértice {} started", env!("CARGO_PKG_VERSION")));
            autostart::migrate();

            let handle = app.handle().clone();
            app.on_menu_event(move |_, e| tray::on_menu(&handle, e.id().as_ref()));
            tray::create(app.handle())?;
            // Another program may own the hotkey: the app still works from the tray.
            for (code, label) in [(Code::KeyU, engine::HOTKEY_LABEL), (Code::KeyP, engine::LAUNCHER_HOTKEY_LABEL), (Code::KeyJ, engine::QUICK_HOTKEY_LABEL)] {
                if let Err(e) = app.global_shortcut().register(Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), code)) {
                    util::log(format!("Hotkey {label} not available (another program uses it): {e}"));
                    engine::lock(&diag::HOTKEY_ERRORS).push(label.to_string());
                }
            }
            ui::start(app.handle(), !hidden, force_widget);

            if let Some(path) = reopen_now.clone() {
                let handle = app.handle().clone();
                std::thread::spawn(move || engine::reopen_forced(&handle, &path));
            }
            let handle = app.handle().clone();
            std::thread::Builder::new().name("poll".into()).spawn(move || poll(handle))?;
            let handle = app.handle().clone();
            std::thread::Builder::new().name("watch".into()).spawn(move || watch::run(handle))?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .unwrap_or_else(|e| {
            show_fatal(&e.to_string());
            std::process::exit(1);
        });

    app.run(|_, e| {
        // Closing the panel or the widget never quits: the app lives in the tray.
        if let RunEvent::ExitRequested { code: None, api, .. } = e {
            api.prevent_exit();
        }
    });
}

/// Startup failed before any window exists.
fn show_fatal(msg: &str) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-Command", "Add-Type -AssemblyName PresentationFramework; [System.Windows.MessageBox]::Show($args[0], 'Vértice')"])
            .arg(format!("{}: {msg}", i18n::tr("Could not start", "No se pudo iniciar")))
            .status();
    }
    eprintln!("Could not start: {msg}");
}

#[cfg(test)]
mod bindings {
    #[test]
    fn export_bindings() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../ui/src/bindings.ts");
        super::specta_builder()
            .export(specta_typescript::Typescript::default().header("// Generated by `cargo test export_bindings` from src-tauri: do not edit.\n/* eslint-disable */"), path)
            .expect("export the TypeScript bindings");
    }
}
