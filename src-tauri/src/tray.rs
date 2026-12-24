//! Tray icon: left click toggles the panel; the menu shows each account's limits and holds
//! settings. Menu events (tray and widget menu) all arrive in `on_menu`.
use serde_json::Value;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::AppHandle;

use crate::engine::refresh_all;
use crate::i18n::tr;
use crate::ui;

const TOOLS: [(&str, &str); 3] = [("claude", "Claude"), ("codex", "Codex"), ("gemini", "Gemini")];

const TRAY_ID: &str = "main";
/// Menu id prefix of a recent project; the rest of the id is its path.
const RECENT: &str = "recent:";

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let mut tray = TrayIconBuilder::with_id(TRAY_ID).tooltip("Vértice").show_menu_on_left_click(false).on_tray_icon_event(|tray, e| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
            ui::toggle_panel(tray.app_handle());
        }
    });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

/// First window of a profile (the 5-hour session); for Gemini the most used model.
fn pct_of(key: &str, a: &Value) -> Option<f64> {
    let ws = a["live"]["windows"].as_array().cloned().unwrap_or_default();
    if key == "gemini" {
        ws.iter().filter_map(|w| w["pct"].as_f64()).fold(None, |m: Option<f64>, x| Some(m.map_or(x, |m| m.max(x))))
    } else {
        ws.first().and_then(|w| w["pct"].as_f64())
    }
}

fn pct_txt(v: Option<f64>) -> String {
    v.map(|v| format!("{}%", v.round())).unwrap_or_else(|| "–".into())
}

fn profiles(s: &Value, key: &str) -> Vec<Value> {
    s["providers"][key]["profiles"].as_array().cloned().unwrap_or_default()
}

fn build_menu(app: &AppHandle, s: &Value) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::new(app)?;
    menu.append(&MenuItem::with_id(app, "open", tr("Open panel", "Abrir panel"), true, None::<&str>)?)?;
    menu.append(&MenuItem::with_id(app, "chat", "Chat", true, None::<&str>)?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    // The last projects opened: one click opens them in VS Code with their account.
    let recent = s["recent"].as_array().cloned().unwrap_or_default();
    if !recent.is_empty() {
        menu.append(&MenuItem::new(app, tr("Recent", "Recientes"), false, None::<&str>)?)?;
        for r in &recent {
            let (Some(path), Some(name)) = (r["path"].as_str(), r["name"].as_str()) else { continue };
            menu.append(&MenuItem::with_id(app, format!("{RECENT}{path}"), format!("    {name}"), true, None::<&str>)?)?;
        }
        menu.append(&PredefinedMenuItem::separator(app)?)?;
    }
    for (key, name) in TOOLS {
        let list = profiles(s, key);
        let sub = Submenu::new(app, name, true)?;
        if list.is_empty() {
            sub.append(&MenuItem::new(
                app,
                if key == "gemini" { tr("Antigravity is not open", "Antigravity no está abierto") } else { tr("Not signed in", "Sin sesión") },
                false,
                None::<&str>,
            )?)?;
        }
        for a in &list {
            let who = match (a["label"].as_str().unwrap_or(""), a["email"].as_str().unwrap_or("")) {
                ("", e) => e.to_string(),
                (l, "") => l.to_string(),
                (l, e) => format!("{l} ({e})"),
            };
            let how = if a["signedIn"] == false {
                tr("not signed in", "sin sesión").into()
            } else if a["signIn"] == "key" {
                tr("API key", "clave de API").into()
            } else {
                pct_txt(pct_of(key, a))
            };
            let line = format!("{who} · {how}");
            sub.append(&MenuItem::new(app, line, false, None::<&str>)?)?;
        }
        menu.append(&sub)?;
    }
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(app, "refresh", tr("Refresh", "Refrescar"), true, None::<&str>)?)?;
    menu.append(&MenuItem::with_id(app, "reopen", tr("Reopen projects with their account", "Reabrir proyectos con su cuenta"), true, None::<&str>)?)?;
    menu.append(&CheckMenuItem::with_id(app, "widget", tr("Floating widget", "Widget flotante"), true, ui::widget_visible(app), None::<&str>)?)?;
    menu.append(&CheckMenuItem::with_id(app, "autostart", tr("Start with Windows", "Iniciar con Windows"), true, s["autostart"] == true, None::<&str>)?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(app, "quit", tr("Quit", "Salir"), true, None::<&str>)?)?;
    Ok(menu)
}

pub fn update(app: &AppHandle, s: &Value) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else { return };
    let pinned = ui::widget_accounts(app);
    // Pinned account (from widget) if set, otherwise the most recently used one.
    let chosen = |key: &str| -> Option<Value> {
        let list = profiles(s, key);
        if let Some(id) = pinned.get(key) {
            if let Some(p) = list.iter().find(|a| a["id"].as_str() == Some(id.as_str())) {
                return Some(p.clone());
            }
        }
        list.into_iter().find(|a| a["active"] == true)
    };
    let part = |key: &str| chosen(key).and_then(|a| pct_of(key, &a));
    let tip = format!("Vértice — Claude {} · Codex {} · Gemini {}", pct_txt(part("claude")), pct_txt(part("codex")), pct_txt(part("gemini")));
    let _ = tray.set_tooltip(Some(tip.chars().take(127).collect::<String>()));
    set_badge(app, &tray, level(highest_for(s, &pinned)));
    if let Ok(menu) = build_menu(app, s) {
        let _ = tray.set_menu(Some(menu));
    }
}

// ---------------- icon colour ----------------

/// The highest 5 h or weekly limit among every Claude and Codex account.
#[cfg(test)]
pub fn highest(s: &Value) -> Option<f64> {
    highest_for(s, &std::collections::BTreeMap::new())
}

/// Same as `highest`, but when a tool has a pinned account in the widget, only checks that account.
pub fn highest_for(s: &Value, pinned: &std::collections::BTreeMap<String, String>) -> Option<f64> {
    ["claude", "codex"]
        .iter()
        .flat_map(|k| {
            let list = profiles(s, k);
            if let Some(id) = pinned.get(*k) {
                let matched: Vec<Value> = list.iter().filter(|a| a["id"].as_str() == Some(id.as_str())).cloned().collect();
                if !matched.is_empty() {
                    return matched;
                }
            }
            list
        })
        .flat_map(|p| p["live"]["windows"].as_array().cloned().unwrap_or_default())
        .filter(|w| matches!(w["minutes"].as_i64(), Some(300) | Some(10080)))
        .filter_map(|w| w["pct"].as_f64())
        .fold(None, |m: Option<f64>, x| Some(m.map_or(x, |m| m.max(x))))
}

/// 0 = green (< 70 %), 1 = amber (< 90 %), 2 = red; None = no data, plain icon.
pub fn level(pct: Option<f64>) -> Option<u8> {
    pct.map(|p| {
        if p >= 90.0 {
            2
        } else if p >= 70.0 {
            1
        } else {
            0
        }
    })
}

const BADGE: [[u8; 3]; 3] = [[46, 160, 67], [222, 160, 30], [218, 54, 51]];

/// The app icon with a coloured dot in the bottom-right corner.
pub fn badge(rgba: &[u8], w: u32, h: u32, level: u8) -> Vec<u8> {
    let mut px = rgba.to_vec();
    let size = w.min(h) as f32;
    let r = size * 0.24;
    let ring = (size * 0.07).max(1.0);
    let (cx, cy) = (w as f32 - r - ring, h as f32 - r - ring);
    let col = BADGE[level.min(2) as usize];
    for y in 0..h {
        for x in 0..w {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            // Anti-aliased: inner dot, then a dark ring that separates it from the icon.
            let (c, a) = if d <= r - 0.5 {
                (col, 1.0)
            } else if d <= r + 0.5 {
                let t = r + 0.5 - d;
                ([(col[0] as f32 * t + 24.0 * (1.0 - t)) as u8, (col[1] as f32 * t + 24.0 * (1.0 - t)) as u8, (col[2] as f32 * t + 24.0 * (1.0 - t)) as u8], 1.0)
            } else if d <= r + ring + 0.5 {
                ([24, 24, 24], (r + ring + 0.5 - d).min(1.0))
            } else {
                continue;
            };
            let i = ((y * w + x) * 4) as usize;
            for k in 0..3 {
                px[i + k] = (c[k] as f32 * a + px[i + k] as f32 * (1.0 - a)) as u8;
            }
            px[i + 3] = (255.0 * a + px[i + 3] as f32 * (1.0 - a)) as u8;
        }
    }
    px
}

fn set_badge(app: &AppHandle, tray: &tauri::tray::TrayIcon, lvl: Option<u8>) {
    static LAST: std::sync::Mutex<Option<Option<u8>>> = std::sync::Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if *last == Some(lvl) {
        return;
    }
    let Some(base) = app.default_window_icon() else { return };
    let icon = match lvl {
        None => base.clone().to_owned(),
        Some(l) => tauri::image::Image::new_owned(badge(base.rgba(), base.width(), base.height(), l), base.width(), base.height()),
    };
    if tray.set_icon(Some(icon)).is_ok() {
        *last = Some(lvl);
    }
}

/// Menu clicks from the tray and from the widget's right-click menu.
pub fn on_menu(app: &AppHandle, id: &str) {
    let app = app.clone();
    match id {
        "open" => ui::open_panel(&app),
        "chat" => ui::open_chat(&app, false),
        "refresh" => {
            std::thread::spawn(move || {
                refresh_all(&app);
            });
        }
        "reopen" => {
            std::thread::spawn(move || crate::engine::reopen_notify(&app));
        }
        "widget" => ui::set_widget(&app, !ui::widget_visible(&app)),
        "widget-hide" => ui::set_widget(&app, false),
        "widget-customize" => ui::open_panel_at(&app, Some(crate::ui::WIDGET_SETTINGS)),
        "autostart" => {
            let _ = crate::autostart::set(!crate::autostart::enabled());
            crate::engine::push_state(&app);
        }
        "quit" => app.exit(0),
        id if id.starts_with(RECENT) => {
            let path = id[RECENT.len()..].to_string();
            std::thread::spawn(move || crate::engine::open_from_shell(&app, &path));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn colour_follows_the_highest_limit() {
        let s = json!({ "providers": {
            "claude": { "profiles": [{ "live": { "windows": [{ "pct": 40.0, "minutes": 300 }, { "pct": 75.0, "minutes": 10080 }] } }] },
            "codex": { "profiles": [{ "live": { "windows": [{ "pct": 95.0, "minutes": null }] } }] },
        } });
        assert_eq!(highest(&s), Some(75.0));
        assert_eq!(level(highest(&s)), Some(1));
        assert_eq!(level(Some(91.0)), Some(2));
        assert_eq!(level(None), None);
    }

    #[test]
    fn badge_paints_the_corner_only() {
        let (w, h) = (32u32, 32u32);
        let base = vec![10u8; (w * h * 4) as usize];
        let out = badge(&base, w, h, 2);
        let at = |x: u32, y: u32| &out[((y * w + x) * 4) as usize..][..4];
        assert_eq!(at(2, 2), &[10, 10, 10, 10]);
        assert_eq!(at(w - 9, h - 9)[..3], BADGE[2]);
    }
}
