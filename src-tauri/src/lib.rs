//! Vértice: tray app with token usage and plan limits for Claude Code, Codex and Gemini
//! (Antigravity), and opening folders in VS Code with the account chosen for each one.
//! It never reads, copies or keeps logins: every account signs in inside its own tool, and
//! the limits are read from what the tools themselves write (see accounts.rs).
//!
//! Layout: `accounts` + `providers` (limits) and `usage` (history scanners), `folders`
//! (accounts and folders) → `engine` (state + refresh) → `commands` / `tray` / `ui`.
mod accounts;
mod autostart;
mod backup;
mod commands;
mod diag;
mod engine;
mod folders;
mod i18n;
mod limits;
mod notify;
mod paths;
mod pricing;
mod providers;
mod shell;
mod tray;
mod ui;
mod usage;
mod util;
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
    }
}

pub fn run() {
    let args: Vec<String> = std::env::args().collect();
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
                        } else {
                            ui::toggle_panel(app);
                        }
                    }
                })
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![
            commands::state_get,
            commands::refresh,
            commands::set_autostart,
            commands::set_explorer,
            commands::set_start_menu,
            commands::set_widget,
            commands::set_notify,
            commands::set_weekly,
            commands::log_get,
            commands::data_dir_open,
            commands::launcher_close,
            commands::backup_get,
            commands::backup_set,
            commands::backup_pick_dir,
            commands::backup_now,
            commands::backup_restore,
            commands::folders_suggest,
            commands::folders_add,
            commands::folders_git,
            commands::widget_height,
            commands::widget_menu,
            commands::open_panel,
            commands::folders_get,
            commands::folders_pick,
            commands::folders_set,
            commands::profile_add,
            commands::profile_rename,
            commands::profile_tools,
            commands::profile_remove,
            commands::profile_open,
            commands::folders_remove,
            commands::folders_open,
            commands::folders_reopen,
            commands::folders_check,
            commands::folders_memory,
            commands::plan_set,
            commands::diagnose,
            commands::set_language,
        ])
        .setup(move |app| {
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
            notify::on_click(app.handle());
            util::log(format!("Vértice {} started", env!("CARGO_PKG_VERSION")));
            autostart::migrate();

            let handle = app.handle().clone();
            app.on_menu_event(move |_, e| tray::on_menu(&handle, e.id().as_ref()));
            tray::create(app.handle())?;
            // Another program may own the hotkey: the app still works from the tray.
            for (code, label) in [(Code::KeyU, engine::HOTKEY_LABEL), (Code::KeyP, engine::LAUNCHER_HOTKEY_LABEL)] {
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
