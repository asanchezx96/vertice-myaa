//! Windows notifications:
//!  - a 5 h or weekly limit gets close (80 % and 95 %), and a limit that got close has reset;
//!  - "use it or lose it": a weekly limit resets within a few hours with plenty left;
//!  - the weekly summary (tokens and estimated cost of last week), once a week;
//!  - what the chat and the watcher (watch.rs) have to say, and the reminders (`remind`).
//!
//! Each one is told once (per account and reset time, or per week), also across restarts:
//! what was already told is kept in alerts.json.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::agenda::{self, Agenda, AgendaDue};
use crate::engine::lock;
use crate::i18n::{es, tr};
use crate::util::{now_ms, write_atomic};

pub const LEVELS: [u8; 2] = [80, 95];
/// A reset is only worth telling about if it happened just now.
const RESET_FRESH_MS: i64 = 30 * 60_000;
/// "Use it or lose it": weekly window resetting within this time with at most USE_PCT used.
const USE_WITHIN_MS: i64 = 6 * 3_600_000;
const USE_PCT: f64 = 60.0;
/// The weekly summary waits until Monday at this hour.
const WEEKLY_HOUR: u32 = 8;

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct NotifyState {
    /// Notifications turned off in Settings.
    pub off: bool,
    /// "tool|account|window|resets_at" → highest level told.
    sent: BTreeMap<String, u8>,
    /// Weekly summary turned off in Settings.
    pub weekly_off: bool,
    /// What the watcher tells of the agents and of the projects, turned off in Settings.
    pub agents_off: bool,
    pub projects_off: bool,
    /// ISO week ("2026-W51") whose Monday summary was already handled.
    week_told: String,
}

pub struct Notifier {
    file: PathBuf,
    st: Mutex<NotifyState>,
}

/// 4 900 000 ms → "1 h 22 min".
pub fn dur_txt(ms: i64) -> String {
    let m = (ms.max(0) + 59_999) / 60_000;
    match m {
        m if m >= 1440 => format!("{} d {} h", m / 1440, (m % 1440) / 60),
        m if m >= 60 => format!("{} h {} min", m / 60, m % 60),
        m => format!("{m} min"),
    }
}

/// Windows that count: those with a known length of 5 h or a week (Claude, Codex).
fn watched(w: &Value) -> bool {
    matches!(w["minutes"].as_i64(), Some(300) | Some(10080))
}

/// Pure part: what to tell, given the app state. Updates `st`.
pub fn evaluate(st: &mut NotifyState, s: &Value, now: i64) -> Vec<(String, String)> {
    let mut out = Vec::new();
    // Forget windows that reset more than a day ago.
    st.sent.retain(|k, _| k.rsplit('|').next().and_then(|r| r.parse::<i64>().ok()).is_none_or(|r| r > now - 86_400_000));
    for (tool, name) in [("claude", "Claude"), ("codex", "Codex")] {
        let profiles = s["providers"][tool]["profiles"].as_array().cloned().unwrap_or_default();
        for p in &profiles {
            let who = match (p["label"].as_str().unwrap_or(""), p["email"].as_str().unwrap_or("")) {
                (l, _) if profiles.len() > 1 && !l.is_empty() => format!(" · {l}"),
                _ => String::new(),
            };
            for w in p["live"]["windows"].as_array().into_iter().flatten().filter(|w| watched(w)) {
                let Some(resets) = w["resetsAt"].as_i64() else { continue };
                let key = format!("{tool}|{}|{}|{resets}", p["id"].as_str().unwrap_or(""), w["key"].as_str().unwrap_or(""));
                let label = w["label"].as_str().unwrap_or(tr("Limit", "Límite"));
                if resets <= now {
                    // It had got close and has now reset.
                    if st.sent.get(&key).is_some_and(|&l| l < 200) && now - resets < RESET_FRESH_MS {
                        out.push(if es() {
                            (format!("{name}{who}: límite reiniciado"), format!("{label}: vuelves a tener el 100 % disponible."))
                        } else {
                            (format!("{name}{who}: limit reset"), format!("{label}: you have 100% available again."))
                        });
                    }
                    if let Some(l) = st.sent.get_mut(&key) {
                        *l = 200; // told (or too late to tell)
                    }
                    continue;
                }
                let pct = w["pct"].as_f64().unwrap_or(0.0);
                // Weekly window about to reset with much left: what is not used is lost.
                let use_key = format!("use|{key}");
                if w["minutes"].as_i64() == Some(10080) && resets - now <= USE_WITHIN_MS && pct <= USE_PCT && !st.sent.contains_key(&use_key) {
                    st.sent.insert(use_key, 1);
                    let (left, when) = ((100.0 - pct).round(), dur_txt(resets - now));
                    out.push(if es() {
                        (
                            format!("{name}{who}: aprovecha el {}", label.to_lowercase()),
                            format!("Te queda el {left} % y se reinicia en {when}. Lo que no uses esta semana se pierde."),
                        )
                    } else {
                        (format!("{name}{who}: use your {}", label.to_lowercase()), format!("{left}% left and it resets in {when}. What you do not use this week is lost."))
                    });
                }
                let told = st.sent.get(&key).copied().unwrap_or(0);
                let Some(&level) = LEVELS.iter().rev().find(|&&l| pct >= l as f64) else { continue };
                if level <= told {
                    continue;
                }
                st.sent.insert(key, level);
                let (p, when) = (pct.round(), dur_txt(resets - now));
                let mut body = if es() { format!("{label} al {p} %. Se reinicia en {when}.") } else { format!("{label} at {p}%. It resets in {when}.") };
                if let Some(eta) = w["eta"].as_i64().filter(|&t| t > now) {
                    let eta = dur_txt(eta - now);
                    body += &if es() { format!(" A este ritmo llegas al 100 % en ~{eta}.") } else { format!(" At this pace you reach 100% in ~{eta}.") };
                }
                out.push((if es() { format!("{name}{who}: {label} al {p} %") } else { format!("{name}{who}: {label} at {p}%") }, body));
            }
        }
    }
    out
}

// ---------------- weekly summary ----------------

/// 12 345 678 → "12.3M" (English) or "12,3 M" (Spanish).
pub fn tok_txt(n: i64) -> String {
    let sp = es();
    let f = |v: f64, en: &str, es_unit: &str| {
        let t = format!("{v:.1}");
        let t = t.trim_end_matches(".0");
        if sp {
            format!("{} {es_unit}", t.replace('.', ","))
        } else {
            format!("{t}{en}")
        }
    };
    match n {
        n if n >= 1_000_000_000 => f(n as f64 / 1e9, "B", "mil M"),
        n if n >= 1_000_000 => f(n as f64 / 1e6, "M", "M"),
        n if n >= 1_000 => f(n as f64 / 1e3, "k", "k"),
        n => n.to_string(),
    }
}

fn usd_txt(v: f64) -> String {
    let t = if v >= 100.0 { format!("${v:.0}") } else { format!("${v:.2}") };
    if es() {
        t.replace('.', ",")
    } else {
        t
    }
}

/// Tokens (all) and estimated USD of { day: { model: counts } } over `days`.
fn sum_days(agg: &Value, days: &[String]) -> (i64, f64) {
    let (mut tok, mut usd) = (0, 0.0);
    for d in days {
        for (model, c) in agg[d].as_object().into_iter().flatten() {
            let Ok(c) = serde_json::from_value::<crate::usage::Counts>(c.clone()) else { continue };
            tok += c.input + c.out + c.cr + c.cw;
            usd += crate::pricing::cost(model, &c).unwrap_or(0.0);
        }
    }
    (tok, usd)
}

/// The Monday summary of the week before `today` (local date), if not told yet this week.
pub fn weekly(st: &mut NotifyState, s: &Value, today: chrono::NaiveDate, hour: u32) -> Option<(String, String)> {
    use chrono::Datelike;
    let w = today.iso_week();
    let week = format!("{}-W{:02}", w.year(), w.week());
    // Needs the history read, and waits until Monday morning.
    if st.week_told == week || s["lastScanAt"].as_i64().unwrap_or(0) == 0 || (today.weekday() == chrono::Weekday::Mon && hour < WEEKLY_HOUR) {
        return None;
    }
    st.week_told = week;
    let monday = today - chrono::Duration::days(today.weekday().num_days_from_monday() as i64);
    let days = |from: i64| -> Vec<String> { (from..from + 7).map(|i| (monday + chrono::Duration::days(i)).format("%Y-%m-%d").to_string()).collect() };
    let (last, before) = (days(-7), days(-14));
    let mut parts = Vec::new();
    let (mut tok, mut usd, mut tok_before) = (0, 0.0, 0);
    for (key, name) in [("claude", "Claude"), ("codex", "Codex"), ("gemini", "Gemini")] {
        let (t, u) = sum_days(&s["usage"][key], &last);
        tok_before += sum_days(&s["usage"][key], &before).0;
        if t > 0 {
            parts.push(format!("{name} {} ≈ {}", tok_txt(t), usd_txt(u)));
        }
        tok += t;
        usd += u;
    }
    if st.weekly_off || tok == 0 {
        return None;
    }
    let mut body = format!("{}. Total ≈ {}", parts.join(" · "), usd_txt(usd));
    if tok_before > 0 {
        let d = (tok as f64 / tok_before as f64 - 1.0) * 100.0;
        let (sign, d) = (if d >= 0.0 { "+" } else { "" }, d.round());
        body += &if es() { format!(" ({sign}{d} % de tokens frente a la semana anterior)") } else { format!(" ({sign}{d}% tokens vs. the week before)") };
    }
    let top = s["usage"]["projects"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(path, tools)| {
            let (t1, u1) = sum_days(&tools["claude"], &last);
            let (t2, u2) = sum_days(&tools["codex"], &last);
            (path, t1 + t2, u1 + u2)
        })
        .filter(|p| p.1 > 0)
        .max_by(|a, b| a.2.total_cmp(&b.2).then(a.1.cmp(&b.1)));
    if let Some((path, _, u)) = top {
        let name = path.rsplit('\\').find(|x| !x.is_empty()).unwrap_or(path);
        body += &format!(". {}: {name} (≈ {})", tr("Top project", "Proyecto principal"), usd_txt(u));
    }
    body.push('.');
    // dd/mm in Spanish, mm/dd in English.
    let fmt = |d: &String| if es() { format!("{}/{}", &d[8..10], &d[5..7]) } else { format!("{}/{}", &d[5..7], &d[8..10]) };
    Some((format!("{}: {} – {}", tr("Your week", "Tu semana"), fmt(&last[0]), fmt(&last[6])), body))
}

impl Notifier {
    pub fn load(data_dir: &Path) -> Self {
        let file = data_dir.join("alerts.json");
        let st = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Notifier { file, st: Mutex::new(st) }
    }

    fn save(&self, st: &NotifyState) {
        if let Ok(b) = serde_json::to_vec(st) {
            let _ = write_atomic(&self.file, &b);
        }
    }

    pub fn enabled(&self) -> bool {
        !lock(&self.st).off
    }

    pub fn set_enabled(&self, on: bool) {
        let mut st = lock(&self.st);
        st.off = !on;
        self.save(&st);
    }

    pub fn weekly_enabled(&self) -> bool {
        !lock(&self.st).weekly_off
    }

    pub fn set_weekly(&self, on: bool) {
        let mut st = lock(&self.st);
        st.weekly_off = !on;
        self.save(&st);
    }

    pub fn agents_enabled(&self) -> bool {
        !lock(&self.st).agents_off
    }

    pub fn set_agents(&self, on: bool) {
        let mut st = lock(&self.st);
        st.agents_off = !on;
        self.save(&st);
    }

    pub fn projects_enabled(&self) -> bool {
        !lock(&self.st).projects_off
    }

    pub fn set_projects(&self, on: bool) {
        let mut st = lock(&self.st);
        st.projects_off = !on;
        self.save(&st);
    }
}

/// Called with every state the app sends out: shows what is new.
pub fn check(app: &AppHandle, s: &Value) {
    let Some(n) = app.try_state::<Notifier>() else { return };
    let mut st = lock(&n.st);
    let before = serde_json::to_string(&*st).unwrap_or_default();
    // Evaluated even when off, so turning it on does not tell about old readings.
    let limits = evaluate(&mut st, s, now_ms());
    let now = chrono::Local::now();
    let week = weekly(&mut st, s, now.date_naive(), chrono::Timelike::hour(&now));
    if serde_json::to_string(&*st).unwrap_or_default() != before {
        n.save(&st);
    }
    // The weekly summary has its own switch (checked inside `weekly`).
    let limits = if st.off { Vec::new() } else { limits };
    drop(st);
    let msgs = limits.into_iter().map(|m| (m, "summary")).chain(week.map(|m| (m, "usage")));
    for ((title, body), view) in msgs {
        crate::util::log(format!("Notification: {title} — {body}"));
        show(app, &title, &body, view);
    }
}

/// Rings a reminder: its notice stays on the screen until the user sees to it, and what they do
/// there is done in the agenda.
pub fn remind(app: &AppHandle, due: &AgendaDue) {
    let now = agenda::now();
    let at = agenda::parse_at(&due.at).unwrap_or(now);
    // Late: the computer was off or asleep.
    let late = now - at > chrono::Duration::minutes(5);
    let was = agenda::when(at, now);
    let when = if late {
        if es() {
            format!("Era para {was}")
        } else {
            format!("It was for {was}")
        }
    } else {
        tr("Reminder", "Recordatorio").to_string()
    };
    crate::util::log(format!("Reminder of {}", due.at));
    #[cfg(windows)]
    {
        use tauri_winrt_notification::{Scenario, Sound, Toast};
        let (h, id) = (app.clone(), due.id);
        let toast = Toast::new(&app_id(app))
            .title(&due.text)
            .text1(&when)
            .scenario(Scenario::Reminder)
            .sound(Some(Sound::Reminder))
            .add_button(tr("Done", "Hecho"), "done")
            .add_button(tr("In 10 min", "En 10 min"), "10")
            .add_button(tr("In 1 hour", "En 1 hora"), "60")
            .on_activated(move |action| {
                let h2 = h.clone();
                let _ = h.run_on_main_thread(move || match action.as_deref() {
                    Some("done") => seen(&h2, id, None),
                    Some(m) if m.parse::<u32>().is_ok() => seen(&h2, id, m.parse().ok()),
                    _ => crate::ui::open_chat(&h2, false),
                });
                Ok(())
            });
        match toast.show() {
            Ok(()) => return,
            Err(e) => crate::util::log(format!("The reminder could not be shown as such: {e}")),
        }
    }
    show(app, &due.text, &when, crate::ui::CHAT);
}

/// A reminder is done, or rings again in `minutes` (0: tomorrow).
pub fn seen(app: &AppHandle, id: i64, minutes: Option<u32>) {
    if app.state::<Agenda>().seen(id, minutes) {
        app.state::<crate::chat::Chat>().push(app);
        crate::engine::push_state(app);
    }
}

/// Who Windows takes the notices as coming from, the same as the plugin does: a copy run from
/// where it is built is not installed, and goes as PowerShell's.
#[cfg(windows)]
fn app_id(app: &AppHandle) -> String {
    let built = std::env::current_exe().ok().is_some_and(|e| ["target\\debug", "target\\release"].iter().any(|t| e.parent().is_some_and(|d| d.ends_with(t))));
    if built {
        tauri_winrt_notification::Toast::POWERSHELL_APP_ID.into()
    } else {
        app.config().identifier.clone()
    }
}

/// A Windows notification; clicking it (while it is on screen) opens the panel on `view`, the
/// chat, or a page of the web in the browser.
pub fn show(app: &AppHandle, title: &str, body: &str, view: &str) {
    use tauri_plugin_notification::NotificationExt;
    let _ = app.notification().builder().title(title).body(body).extra("view", view).show();
}

/// Clicks on the notifications open the panel where the notice points.
pub fn on_click(app: &AppHandle) {
    use tauri_plugin_notification::NotificationExt;
    let h = app.clone();
    let _ = app.notification().on_action(move |a| {
        if a.action_id() != "tap" {
            return;
        }
        let view = a.notification().and_then(|n| n.extra().get("view")).and_then(Value::as_str).map(str::to_string);
        let h2 = h.clone();
        let _ = h.run_on_main_thread(move || match view.as_deref() {
            Some(crate::ui::CHAT) => crate::ui::open_chat(&h2, false),
            Some(url) if url.starts_with("https://") => {
                let _ = crate::chat::open_link(url);
            }
            view => crate::ui::open_panel_at(&h2, view),
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const H: i64 = 3_600_000;

    fn state(pct: f64, resets: i64) -> Value {
        json!({ "providers": { "claude": { "profiles": [{ "id": "", "label": "Normal", "email": "a@b.c",
            "live": { "windows": [
                { "key": "five_hour", "label": "Session (5 h)", "pct": pct, "resetsAt": resets, "minutes": 300, "eta": null },
                { "key": "seven_day_x", "label": "Other", "pct": 99.0, "resetsAt": resets, "minutes": null }
            ] } }] } } })
    }

    #[test]
    fn each_level_once_then_the_reset() {
        let mut st = NotifyState::default();
        let now = 10 * H;
        assert!(evaluate(&mut st, &state(50.0, now + H), now).is_empty());
        let m = evaluate(&mut st, &state(81.0, now + H), now);
        assert_eq!(m.len(), 1, "only the 5 h window is watched");
        assert!(m[0].0.contains("81%") && m[0].1.contains("1 h 0 min"));
        assert!(evaluate(&mut st, &state(85.0, now + H), now).is_empty());
        assert_eq!(evaluate(&mut st, &state(96.0, now + H), now).len(), 1);
        assert!(evaluate(&mut st, &state(99.0, now + H), now).is_empty());
        // After the reset: told once.
        let later = now + H + 60_000;
        let m = evaluate(&mut st, &state(99.0, now + H), later);
        assert!(m.len() == 1 && m[0].0.contains("reset"));
        assert!(evaluate(&mut st, &state(99.0, now + H), later).is_empty());
        // The next window starts from scratch.
        assert_eq!(evaluate(&mut st, &state(90.0, later + 5 * H), later).len(), 1);
    }

    #[test]
    fn use_it_or_lose_it_once() {
        let mut st = NotifyState::default();
        let now = 100 * H;
        let s = json!({ "providers": { "codex": { "profiles": [{ "id": "", "label": "", "live": { "windows": [
            { "key": "secondary", "label": "Weekly", "pct": 30.0, "resetsAt": now + 3 * H, "minutes": 10080 }
        ] } }] } } });
        let m = evaluate(&mut st, &s, now);
        assert!(m.len() == 1 && m[0].1.contains("70%"), "{m:?}");
        assert!(evaluate(&mut st, &s, now + 60_000).is_empty());
    }

    #[test]
    fn weekly_summary() {
        let day = |d: &str| {
            json!({ "claude-opus-5-5": { "in": 1_000_000, "out": 0, "cr": 0, "cw": 0, "n": 1 } }).as_object().cloned().map(|o| (d.to_string(), Value::Object(o))).unwrap()
        };
        let claude: serde_json::Map<String, Value> = [day("2026-12-08"), day("2026-12-09"), day("2026-12-02")].into_iter().collect();
        let s = json!({ "lastScanAt": 1, "usage": { "claude": claude, "codex": {}, "gemini": {},
            "projects": { "C:\\p\\vertice": { "claude": { "2026-12-08": claude["2026-12-08"].clone() } } } } });
        let mut st = NotifyState::default();
        let mon = chrono::NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        assert!(weekly(&mut st, &s, mon, 7).is_none(), "waits until 8:00");
        let (title, body) = weekly(&mut st, &s, mon, 9).unwrap();
        assert_eq!(title, "Your week: 12/07 – 12/13");
        assert!(body.contains("Claude 2M ≈ $8.00") && body.contains("+100%") && body.contains("vertice"), "{body}");
        assert!(weekly(&mut st, &s, mon, 10).is_none(), "once a week");
    }

    #[test]
    fn durations() {
        assert_eq!(dur_txt(59 * 60_000), "59 min");
        assert_eq!(dur_txt(H + 22 * 60_000), "1 h 22 min");
        assert_eq!(dur_txt(26 * H), "1 d 2 h");
    }
}
