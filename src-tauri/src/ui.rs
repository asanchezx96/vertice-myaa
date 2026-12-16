//! The two windows. To keep memory low the panel exists only while it is open: closing it
//! destroys its webview, and the tray / hotkey create it again. The widget stays alive.
use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

use crate::engine::lock;
use crate::i18n::tr;
use crate::util::write_atomic;

pub const PANEL: &str = "main";
pub const WIDGET: &str = "widget";
/// Panel place of the widget's options: view|subtab group:tab (see the panel's goto handling).
pub const WIDGET_SETTINGS: &str = "settings|settings:general";
pub const LAUNCHER: &str = "launcher";
const WIDGET_W: f64 = 540.0;
/// Same for every webview (they share one WebView2 browser process). Tauri's defaults plus
/// software rendering: the GPU process was the biggest single memory user, and two small
/// static pages do not need it.
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-gpu";

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct WidgetCfg {
    pub show: bool,
    pub x: Option<f64>,
    pub y: Option<f64>,
    /// Account id pinned per tool ("claude" / "codex") for the widget and tray icon.
    pub accounts: std::collections::BTreeMap<String, String>,
}
impl Default for WidgetCfg {
    fn default() -> Self {
        WidgetCfg { show: true, x: None, y: None, accounts: Default::default() }
    }
}

pub struct WidgetState {
    file: PathBuf,
    pub cfg: Mutex<WidgetCfg>,
}

impl WidgetState {
    /// Loads widget.json.
    pub fn load(data_dir: &std::path::Path) -> Self {
        let file = data_dir.join("widget.json");
        let read = |p: &std::path::Path| std::fs::read(p).ok().and_then(|b| serde_json::from_slice::<WidgetCfg>(&b).ok());
        let cfg = read(&file).unwrap_or_default();
        WidgetState { file, cfg: Mutex::new(cfg) }
    }
    pub fn save(&self) {
        if let Ok(b) = serde_json::to_vec(&*lock(&self.cfg)) {
            let _ = write_atomic(&self.file, &b);
        }
    }
}

// ---------------- panel ----------------

pub fn open_panel(app: &AppHandle) {
    open_panel_at(app, None);
}

/// The `goto` event: the panel switches to this section ("usage", "accounts"…).
#[derive(serde::Serialize, specta::Type, Clone, tauri_specta::Event)]
#[tauri_specta(event_name = "goto")]
pub struct GotoEvent(pub String);

/// Opens the panel on a section ("usage", "accounts"…), e.g. from a notification.
pub fn open_panel_at(app: &AppHandle, view: Option<&str>) {
    if let Some(w) = app.get_webview_window(PANEL) {
        if let Some(v) = view {
            use tauri_specta::Event;
            let _ = GotoEvent(v.into()).emit(app);
        }
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    // 1040×720, or 90 % of the screen when that is smaller.
    let (w, h) = app
        .primary_monitor()
        .ok()
        .flatten()
        .map(|m| {
            let s = m.work_area().size.to_logical::<f64>(m.scale_factor());
            (1040f64.min(s.width * 0.9), 720f64.min(s.height * 0.9))
        })
        .unwrap_or((1040.0, 720.0));
    let built = WebviewWindowBuilder::new(app, PANEL, WebviewUrl::App(view.map_or("index.html".into(), |v| format!("index.html#{v}")).into()))
        .title("Vértice")
        .decorations(false)
        .shadow(true)
        .additional_browser_args(BROWSER_ARGS)
        .inner_size(w, h)
        .min_inner_size(760f64.min(w), 520f64.min(h))
        .center()
        .build();
    if let Err(e) = built {
        crate::util::log(format!("Could not open the panel: {e}"));
    }
}

// ---------------- launcher (Ctrl+Alt+P) ----------------

/// Small box to type a project's name and open it with its account. Created on demand and
/// closed as soon as it loses focus.
pub fn toggle_launcher(app: &AppHandle) {
    if app.get_webview_window(LAUNCHER).is_some() {
        close_launcher(app);
        return;
    }
    let built = WebviewWindowBuilder::new(app, LAUNCHER, WebviewUrl::App("launcher.html".into()))
        .title(tr("Vértice — open project", "Vértice — abrir proyecto"))
        .additional_browser_args(BROWSER_ARGS)
        .inner_size(580.0, 400.0)
        .center()
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .focused(true)
        .build();
    match built {
        Ok(w) => {
            let app2 = app.clone();
            w.on_window_event(move |e| {
                if let WindowEvent::Focused(false) = e {
                    close_launcher(&app2);
                }
            });
            let _ = w.set_focus();
        }
        Err(e) => crate::util::log(format!("Could not open the launcher: {e}")),
    }
}

pub fn close_launcher(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(LAUNCHER) {
        let _ = w.close();
    }
}

pub fn toggle_panel(app: &AppHandle) {
    match app.get_webview_window(PANEL) {
        Some(w) if w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) => {
            let _ = w.close();
        }
        _ => open_panel(app),
    }
}

// ---------------- widget ----------------

fn on_screen(app: &AppHandle, x: f64, y: f64) -> bool {
    app.available_monitors().unwrap_or_default().iter().any(|m| {
        let sf = m.scale_factor();
        let p = m.position().to_logical::<f64>(sf);
        let s = m.size().to_logical::<f64>(sf);
        x >= p.x && x < p.x + s.width && y >= p.y && y < p.y + s.height
    })
}

fn create_widget(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let ws = app.state::<WidgetState>();
    let cfg = lock(&ws.cfg).clone();
    let (x, y) = match (cfg.x, cfg.y) {
        (Some(x), Some(y)) if on_screen(app, x, y) => (x, y),
        _ => {
            let m = app.primary_monitor().ok().flatten();
            let (mx, my, mw) = m
                .map(|m| {
                    let sf = m.scale_factor();
                    let p = m.position().to_logical::<f64>(sf);
                    (p.x, p.y, m.size().to_logical::<f64>(sf).width)
                })
                .unwrap_or((0.0, 0.0, 1280.0));
            (mx + mw - WIDGET_W - 12.0, my + 12.0)
        }
    };
    let w = WebviewWindowBuilder::new(app, WIDGET, WebviewUrl::App("widget.html".into()))
        .title("Vértice — widget")
        .additional_browser_args(BROWSER_ARGS)
        .inner_size(WIDGET_W, 120.0)
        .position(x, y)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .focused(false)
        .visible(false)
        .build()?;
    let app2 = app.clone();
    w.on_window_event(move |e| {
        if let WindowEvent::Moved(pos) = e {
            if let Some(win) = app2.get_webview_window(WIDGET) {
                let sf = win.scale_factor().unwrap_or(1.0);
                let p = pos.to_logical::<f64>(sf);
                let ws = app2.state::<WidgetState>();
                {
                    let mut c = lock(&ws.cfg);
                    c.x = Some(p.x);
                    c.y = Some(p.y);
                }
                ws.save();
            }
        }
    });
    Ok(w)
}

pub fn set_widget(app: &AppHandle, on: bool) {
    let ws = app.state::<WidgetState>();
    lock(&ws.cfg).show = on;
    ws.save();
    match (on, app.get_webview_window(WIDGET)) {
        (true, None) => {
            let _ = create_widget(app);
        }
        (false, Some(w)) => {
            let _ = w.close();
        }
        _ => {}
    }
    crate::engine::push_state(app);
}

pub fn widget_visible(app: &AppHandle) -> bool {
    app.get_webview_window(WIDGET).is_some()
}

pub fn widget_accounts(app: &AppHandle) -> std::collections::BTreeMap<String, String> {
    app.try_state::<WidgetState>().map(|ws| lock(&ws.cfg).accounts.clone()).unwrap_or_default()
}

pub fn set_widget_accounts(app: &AppHandle, accounts: std::collections::BTreeMap<String, String>) {
    let ws = app.state::<WidgetState>();
    lock(&ws.cfg).accounts = accounts;
    ws.save();
    crate::engine::push_state(app);
}

/// Called by the widget page with its content size (it depends on what the user chose to show):
/// fit the window to it, inside the screen.
pub fn fit_widget(app: &AppHandle, width: f64, h: f64) {
    let Some(w) = app.get_webview_window(WIDGET) else { return };
    let width = width.clamp(160.0, 1400.0).round();
    let height = h.clamp(40.0, 700.0).round();
    let sf = w.scale_factor().unwrap_or(1.0);
    let _ = w.set_size(LogicalSize::new(width, height));
    if let (Ok(pos), Ok(Some(m))) = (w.outer_position(), w.current_monitor()) {
        let p = pos.to_logical::<f64>(sf);
        let area = m.work_area();
        let mp = area.position.to_logical::<f64>(sf);
        let ms = area.size.to_logical::<f64>(sf);
        let x = p.x.clamp(mp.x, (mp.x + ms.width - width).max(mp.x));
        let y = p.y.clamp(mp.y, (mp.y + ms.height - height).max(mp.y));
        if (x, y) != (p.x, p.y) {
            let _ = w.set_position(LogicalPosition::new(x, y));
        }
    }
    if !w.is_visible().unwrap_or(true) {
        let _ = w.show();
    }
}

pub fn widget_menu(app: &AppHandle) -> tauri::Result<()> {
    let Some(w) = app.get_webview_window(WIDGET) else { return Ok(()) };
    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "open", tr("Open panel", "Abrir panel"), true, None::<&str>)?,
            &MenuItem::with_id(app, "refresh", tr("Refresh", "Refrescar"), true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "widget-customize", tr("Customize widget…", "Personalizar widget…"), true, None::<&str>)?,
            &MenuItem::with_id(app, "widget-hide", tr("Hide widget", "Ocultar widget"), true, None::<&str>)?,
        ],
    )?;
    w.popup_menu(&menu)
}

/// Creates the windows at startup.
pub fn start(app: &AppHandle, show_panel: bool, force_widget: bool) {
    let ws = app.state::<WidgetState>();
    if force_widget && !lock(&ws.cfg).show {
        lock(&ws.cfg).show = true;
        ws.save();
    }
    if lock(&ws.cfg).show {
        let _ = create_widget(app);
    }
    if show_panel {
        open_panel(app);
    }
}
