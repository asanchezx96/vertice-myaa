//! The windows. To keep memory low the panel exists only while it is open: closing it
//! destroys its webview, and the tray / hotkey create it again. The chat and the launcher work
//! the same way. The widget stays alive.
use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::{AppHandle, LogicalSize, Manager, Monitor, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

use crate::engine::lock;
use crate::i18n::tr;
use crate::util::write_atomic;

pub const PANEL: &str = "main";
pub const WIDGET: &str = "widget";
/// Panel place of the widget's options: view|subtab group:tab (see the panel's goto handling).
pub const WIDGET_SETTINGS: &str = "settings|settings:general";
pub const LAUNCHER: &str = "launcher";
pub const CHAT: &str = "chat";
pub const QUICK: &str = "quick";
const WIDGET_W: f64 = 540.0;
/// Transparent margin of the widget window around its card (`#w` in widget.css).
const WIDGET_EDGE: f64 = 6.0;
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
    /// Size the user gave the chat window.
    pub chat: Option<(f64, f64)>,
}
impl Default for WidgetCfg {
    fn default() -> Self {
        WidgetCfg { show: true, x: None, y: None, accounts: Default::default(), chat: None }
    }
}

pub struct WidgetState {
    file: PathBuf,
    pub cfg: Mutex<WidgetCfg>,
    dock: Mutex<Dock>,
}

impl WidgetState {
    /// Loads widget.json.
    pub fn load(data_dir: &std::path::Path) -> Self {
        let file = data_dir.join("widget.json");
        let read = |p: &std::path::Path| std::fs::read(p).ok().and_then(|b| serde_json::from_slice::<WidgetCfg>(&b).ok());
        let cfg = read(&file).unwrap_or_default();
        WidgetState { file, cfg: Mutex::new(cfg), dock: Default::default() }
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

// ---------------- quick note (Ctrl+Alt+J) ----------------

/// One line to write down whatever comes up without leaving what the user is doing: it goes to
/// the chat, and what became of it is told with a notice. It does not close by itself with
/// something written.
pub fn toggle_quick(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(QUICK) {
        if w.is_focused().unwrap_or(false) {
            close_quick(app);
        } else {
            let _ = w.set_focus();
        }
        return;
    }
    let built = WebviewWindowBuilder::new(app, QUICK, WebviewUrl::App("quick.html".into()))
        .title(tr("Vértice — quick note", "Vértice — nota rápida"))
        .additional_browser_args(BROWSER_ARGS)
        .inner_size(620.0, 170.0)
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
            let _ = w.set_focus();
        }
        Err(e) => crate::util::log(format!("Could not open the quick note: {e}")),
    }
}

pub fn close_quick(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(QUICK) {
        let _ = w.close();
    }
}

// ---------------- chat ----------------

const CHAT_SIZE: (f64, f64) = (420.0, 560.0);
const CHAT_MIN: (f64, f64) = (340.0, 320.0);

/// A rectangle: x, y, width, height.
type Rect = (f64, f64, f64, f64);

/// The widget and the open chat as the last move left them, in physical pixels: the chat
/// follows the widget from there.
#[derive(Default)]
struct Dock {
    widget: Option<Rect>,
    chat: Option<Rect>,
    /// Size given to the chat, in logical pixels: another one means the user resized it.
    size: (f64, f64),
    /// The user moved the chat away from the widget: it keeps that distance.
    apart: bool,
}

/// Where a window of `size` goes next to `near` (the widget's card): under it with their right edges
/// aligned, or above it when there is more room there; at one side when it fits in neither
/// (the widget with its projects unfolded). Always inside `area`.
fn beside(near: Rect, size: (f64, f64), area: Rect) -> Rect {
    const GAP: f64 = 8.0;
    let (nx, ny, nw, nh) = near;
    let (ax, ay, aw, ah) = area;
    let w = size.0.min(aw);
    let (below, above) = (ay + ah - (ny + nh + GAP), ny - GAP - ay);
    let (left, right) = (nx - GAP - ax, ax + aw - (nx + nw + GAP));
    if below.max(above) < CHAT_MIN.1 && left.max(right) >= w {
        let h = size.1.min(ah);
        let x = if left >= w { nx - GAP - w } else { nx + nw + GAP };
        return (x, ny.clamp(ay, ay + ah - h), w, h);
    }
    let under = below >= size.1 || below >= above;
    let h = size.1.min(below.max(above)).max(CHAT_MIN.1.min(ah));
    let y = if under { ny + nh + GAP } else { ny - GAP - h };
    ((nx + nw - w).clamp(ax, ax + aw - w), y.clamp(ay, ay + ah - h), w, h)
}

/// Resizing a window leaves at least one corner where it was; moving it leaves none.
fn moved(was: Rect, now: Rect) -> bool {
    let same = |a: f64, b: f64| (a - b).abs() <= 2.0;
    let x = same(was.0, now.0) || same(was.0 + was.2, now.0 + now.2);
    let y = same(was.1, now.1) || same(was.1 + was.3, now.1 + now.3);
    !(x && y)
}

/// `r` moved as little as possible to be inside `area` (its top left corner if it is bigger).
fn inside(r: Rect, area: Rect) -> Rect {
    let fit = |v: f64, len: f64, from: f64, room: f64| v.min(from + room - len).max(from);
    (fit(r.0, r.2, area.0, area.2), fit(r.1, r.3, area.1, area.3), r.2, r.3)
}

/// A window's place on the screen, in physical pixels.
fn place(w: &WebviewWindow) -> Option<Rect> {
    let (p, s) = (w.outer_position().ok()?, w.outer_size().ok()?);
    Some((p.x.into(), p.y.into(), s.width.into(), s.height.into()))
}

fn work_area(m: &Monitor) -> Rect {
    let a = m.work_area();
    (a.position.x.into(), a.position.y.into(), a.size.width.into(), a.size.height.into())
}

/// Place for the chat beside the widget, in logical pixels of the widget's monitor, and that
/// monitor's scale.
fn chat_place(app: &AppHandle) -> Option<(Rect, f64)> {
    let w = app.get_webview_window(WIDGET)?;
    let m = w.current_monitor().ok().flatten()?;
    let sf = m.scale_factor();
    let logical = |r: Rect| (r.0 / sf, r.1 / sf, r.2 / sf, r.3 / sf);
    let (x, y, w, h) = logical(place(&w)?);
    let card = (x + WIDGET_EDGE, y + WIDGET_EDGE, w - 2.0 * WIDGET_EDGE, h - 2.0 * WIDGET_EDGE);
    let size = lock(&app.state::<WidgetState>().cfg).chat.unwrap_or(CHAT_SIZE);
    Some((beside(card, size, logical(work_area(&m))), sf))
}

/// Puts the chat beside the widget. `false` when there is no widget to put it beside.
fn dock_chat(app: &AppHandle, chat: &WebviewWindow) -> bool {
    let Some(((x, y, w, h), sf)) = chat_place(app) else { return false };
    // Windows adds an invisible border to the window: what must line up is what is seen.
    let border = match (chat.inner_position(), chat.outer_position()) {
        (Ok(i), Ok(o)) => (i.x - o.x, i.y - o.y),
        _ => (0, 0),
    };
    // First the place: on another monitor the size depends on its scale.
    let _ = chat.set_position(PhysicalPosition::new((x * sf).round() as i32 - border.0, (y * sf).round() as i32 - border.1));
    let ws = app.state::<WidgetState>();
    let size = lock(&ws.dock).size;
    if size != (w, h) {
        let _ = chat.set_size(LogicalSize::new(w, h));
        lock(&ws.dock).size = (w, h);
    }
    true
}

/// The chat window: on demand, always on top like the widget it opens from. It stays open
/// when it loses focus, so an answer can be read while working in another window.
pub fn open_chat(app: &AppHandle, toggle: bool) {
    if let Some(w) = app.get_webview_window(CHAT) {
        if toggle && w.is_visible().unwrap_or(false) {
            minimize_chat(app);
            return;
        }
        // The monitor it was on may be gone.
        let lost = place(&w).is_some_and(|r| matches!(w.monitor_from_point(r.0 + r.2 / 2.0, r.1 + r.3 / 2.0), Ok(None)));
        if lost {
            dock_chat(app, &w);
        }
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let near = chat_place(app);
    let mut b = WebviewWindowBuilder::new(app, CHAT, WebviewUrl::App("chat.html".into()))
        .title("Vértice — chat")
        .additional_browser_args(BROWSER_ARGS)
        .decorations(false)
        .shadow(true)
        .maximizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .min_inner_size(CHAT_MIN.0, CHAT_MIN.1)
        .focused(true);
    let size = near.map_or_else(|| lock(&app.state::<WidgetState>().cfg).chat.unwrap_or(CHAT_SIZE), |((_, _, w, h), _)| (w, h));
    b = b.inner_size(size.0, size.1);
    b = match near {
        Some(((x, y, _, _), _)) => b.position(x, y),
        None => b.center(),
    };
    match b.build() {
        Ok(w) => {
            let widget = app.get_webview_window(WIDGET).and_then(|w| place(&w));
            let ws = app.state::<WidgetState>();
            *lock(&ws.dock) = Dock { widget, chat: None, size, apart: false };
            let apart = !dock_chat(app, &w);
            let chat = place(&w);
            {
                let mut d = lock(&ws.dock);
                (d.chat, d.apart) = (chat, apart);
            }
            let app2 = app.clone();
            w.on_window_event(move |e| {
                if let WindowEvent::CloseRequested { .. } = e {
                    remember_chat_size(&app2);
                    // Closed while the user was dictating.
                    let app3 = app2.clone();
                    std::thread::spawn(move || app3.state::<crate::speech::Speech>().forget());
                }
            });
            let _ = w.set_focus();
        }
        Err(e) => crate::util::log(format!("Could not open the chat: {e}")),
    }
}

/// Keeps the size the user gave the chat; not the one it got for lack of room.
fn remember_chat_size(app: &AppHandle) {
    let Some(w) = app.get_webview_window(CHAT) else { return };
    let (Ok(s), Ok(sf)) = (w.inner_size(), w.scale_factor()) else { return };
    let s = s.to_logical::<f64>(sf);
    let ws = app.state::<WidgetState>();
    {
        let mut d = lock(&ws.dock);
        // A few pixels are rounding, from going through monitors with another scale.
        if (s.width - d.size.0).abs() <= 4.0 && (s.height - d.size.1).abs() <= 4.0 {
            return;
        }
        d.size = (s.width, s.height);
    }
    lock(&ws.cfg).chat = Some((s.width.max(CHAT_MIN.0).round(), s.height.max(CHAT_MIN.1).round()));
    ws.save();
}

/// The widget moved or changed size: the open chat goes with it.
fn chat_follows(app: &AppHandle) {
    let Some(now) = app.get_webview_window(WIDGET).and_then(|w| place(&w)) else { return };
    let ws = app.state::<WidgetState>();
    let was = lock(&ws.dock).widget.replace(now);
    let Some(chat) = app.get_webview_window(CHAT) else { return };
    let (Some(was), Some(cur)) = (was, place(&chat)) else { return };
    if was == now {
        return;
    }
    remember_chat_size(app);
    let apart = {
        let mut d = lock(&ws.dock);
        d.apart = d.apart || d.chat.is_none_or(|c| moved(c, cur));
        d.apart
    };
    if apart {
        let to = (cur.0 + now.0 - was.0, cur.1 + now.1 - was.1, cur.2, cur.3);
        // The monitor it gets to; past the edge of the last one, the one it is on.
        let m = chat.monitor_from_point(to.0 + to.2 / 2.0, to.1 + to.3 / 2.0).ok().flatten();
        let Some(m) = m.or_else(|| chat.current_monitor().ok().flatten()) else { return };
        let to = inside(to, work_area(&m));
        let _ = chat.set_position(PhysicalPosition::new(to.0.round() as i32, to.1.round() as i32));
    } else {
        dock_chat(app, &chat);
    }
    let left = place(&chat);
    lock(&ws.dock).chat = left;
}

/// Puts the window out of the way as it is, with what was being written: opening the chat brings
/// it back. Hidden, not minimized: it has no button in the taskbar to come back from.
pub fn minimize_chat(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(CHAT) {
        remember_chat_size(app);
        let _ = w.hide();
    }
}

/// Whether the user can see the chat.
pub fn chat_in_view(app: &AppHandle) -> bool {
    app.get_webview_window(CHAT).is_some_and(|w| w.is_visible().unwrap_or(false))
}

/// Closes the window; an answer on its way goes on and is there the next time.
pub fn close_chat(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(CHAT) {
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
        if let WindowEvent::Moved(_) | WindowEvent::Resized(_) = e {
            chat_follows(&app2);
        }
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

/// Place of a window that takes another `size`, inside `area`. It keeps its top left corner, or
/// its right edge with `from_right`.
fn resized(now: Rect, size: (f64, f64), area: Rect, from_right: bool) -> Rect {
    let x = if from_right { now.0 + now.2 - size.0 } else { now.0 };
    inside((x, now.1, size.0, size.1), area)
}

/// Called by the widget page with its size (it depends on what the user chose to show and on the
/// width they gave it): fit the window to it, inside the screen. `from_right`: it is being
/// dragged by its left edge, so the right one stays where it is.
pub fn fit_widget(app: &AppHandle, width: f64, height: f64, from_right: bool) {
    let Some(w) = app.get_webview_window(WIDGET) else { return };
    let sf = w.scale_factor().unwrap_or(1.0);
    let size = ((width.clamp(160.0, 1400.0) * sf).ceil(), (height.clamp(40.0, 700.0) * sf).ceil());
    if let (Some(now), Ok(Some(m))) = (place(&w), w.current_monitor()) {
        let to = resized(now, size, work_area(&m), from_right);
        if to != now {
            // In one go: moving it and then resizing it would make the edge that stays tremble.
            #[cfg(windows)]
            if let Ok(h) = w.hwnd() {
                crate::win::place_window(h.0, to.0 as i32, to.1 as i32, to.2 as i32, to.3 as i32);
            }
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
            &MenuItem::with_id(app, "chat", "Chat", true, None::<&str>)?,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chat_opens_beside_the_widget_and_inside_the_screen() {
        let area = (0.0, 0.0, 1920.0, 1040.0);
        // Under it, right edges aligned.
        assert_eq!(beside((1400.0, 12.0, 500.0, 90.0), (420.0, 560.0), area), (1480.0, 110.0, 420.0, 560.0));
        // The widget at the bottom: above it.
        assert_eq!(beside((1400.0, 940.0, 500.0, 90.0), (420.0, 560.0), area), (1480.0, 372.0, 420.0, 560.0));
        // The widget at the left edge, narrower than the chat.
        assert_eq!(beside((0.0, 12.0, 200.0, 90.0), (420.0, 560.0), area).0, 0.0);
        // A short screen: as tall as the room there is, never outside.
        let (x, y, w, h) = beside((800.0, 300.0, 400.0, 90.0), (420.0, 560.0), (0.0, 0.0, 1280.0, 680.0));
        assert!(x >= 0.0 && x + w <= 1280.0 && y >= 0.0 && y + h <= 680.0 && h >= CHAT_MIN.1);
        // Another monitor, left of the main one.
        let (x, _, w, _) = beside((-300.0, 12.0, 290.0, 90.0), (420.0, 560.0), (-1920.0, 0.0, 1920.0, 1040.0));
        assert!(x >= -1920.0 && x + w <= 0.0);
        // The widget with its projects unfolded, as tall as the screen: at its left, or at its right.
        assert_eq!(beside((900.0, 12.0, 500.0, 700.0), (420.0, 560.0), (0.0, 0.0, 1536.0, 816.0)), (472.0, 12.0, 420.0, 560.0));
        assert_eq!(beside((100.0, 300.0, 500.0, 500.0), (420.0, 560.0), (0.0, 0.0, 1536.0, 816.0)), (608.0, 256.0, 420.0, 560.0));
    }

    #[test]
    fn the_widget_grows_from_the_edge_that_is_dragged_and_stays_on_the_screen() {
        let area = (0.0, 0.0, 1920.0, 1040.0);
        let now = (1000.0, 12.0, 500.0, 90.0);
        assert_eq!(resized(now, (600.0, 80.0), area, false), (1000.0, 12.0, 600.0, 80.0), "by the right edge");
        assert_eq!(resized(now, (600.0, 80.0), area, true), (900.0, 12.0, 600.0, 80.0), "by the left edge");
        assert_eq!(resized(now, (300.0, 160.0), area, true), (1200.0, 12.0, 300.0, 160.0), "narrower");
        assert_eq!(resized((1400.0, 1000.0, 500.0, 40.0), (600.0, 90.0), area, false), (1320.0, 950.0, 600.0, 90.0), "at the corner");
    }

    #[test]
    fn a_resized_chat_is_not_a_moved_one() {
        let was = (100.0, 100.0, 400.0, 500.0);
        assert!(!moved(was, was));
        assert!(!moved(was, (100.0, 100.0, 450.0, 600.0)), "by the bottom right corner");
        assert!(!moved(was, (50.0, 100.0, 450.0, 500.0)), "by the left edge");
        assert!(moved(was, (130.0, 100.0, 400.0, 500.0)), "sideways");
        assert!(moved(was, (100.0, 90.0, 400.0, 500.0)), "up");
    }

    #[test]
    fn a_chat_apart_stays_on_the_screen() {
        let area = (0.0, 0.0, 1920.0, 1040.0);
        assert_eq!(inside((300.0, 200.0, 420.0, 560.0), area), (300.0, 200.0, 420.0, 560.0));
        assert_eq!(inside((1700.0, -50.0, 420.0, 560.0), area), (1500.0, 0.0, 420.0, 560.0));
        assert_eq!(inside((-10.0, 200.0, 2000.0, 1200.0), area), (0.0, 0.0, 2000.0, 1200.0));
    }
}
