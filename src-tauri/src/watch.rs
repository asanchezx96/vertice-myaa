//! What Vértice sees to by itself while the user is at something else: the agenda (agenda.rs),
//! whose reminders ring and whose tasks are asked to the agent; the agents that end or wait for
//! the user in another window (turns.rs), and the repositories that were left halfway or whose
//! checks fail (repos.rs). Each of the last two has its switch in Settings.
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{Datelike, Weekday};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::agenda::{self, Agenda, AgendaKind, Fired};
use crate::chat::Chat;
use crate::engine::{lock, Core};
use crate::folders::{folder_name, within, Project};
use crate::i18n::{es, tr};
use crate::notify::{self, Notifier};
use crate::repos::{self, Checker, Told};
use crate::turns::{News, Turns, What};
use crate::util::{log, now_ms, write_atomic};

const EVERY: Duration = Duration::from_secs(5);
/// Windows has just started and the network may not be there yet.
const FIRST: Duration = Duration::from_secs(12);
const PUSHES_EVERY: Duration = Duration::from_secs(60);
/// From this hour of a working day it is told what was left halfway.
const LEFT_FROM: u32 = 9;
/// The user is not in front of the computer after this long without touching it.
const AWAY: Duration = Duration::from_secs(60);

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Saved {
    repos: Told,
}

pub fn run(app: AppHandle) {
    let data = app.state::<Arc<Core>>().data_dir.clone();
    let file = data.join("watch.json");
    let mut saved: Saved = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let mut turns = Turns::new(data.join("general-chat"));
    let mut checker = Checker::default();
    let mut last_pushes = Instant::now();
    std::thread::sleep(FIRST);
    loop {
        // Whatever fails in one round, the reminders go on.
        let round = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            agenda_now(&app);
            let n = app.state::<Notifier>();
            // Read even when it is off: turning it on does not tell what is old.
            let news = turns.look();
            if n.agents_enabled() {
                news.iter().for_each(|x| tell_turn(&app, x));
            }
            if n.projects_enabled() && last_pushes.elapsed() >= PUSHES_EVERY {
                last_pushes = Instant::now();
                let before = serde_json::to_string(&saved).unwrap_or_default();
                look_at_repos(&app, &mut saved.repos, &mut checker);
                let after = serde_json::to_string(&saved).unwrap_or_default();
                if after != before {
                    let _ = write_atomic(&file, after.as_bytes());
                }
            }
        }));
        if round.is_err() {
            log("The watcher failed in one of its rounds");
        }
        std::thread::sleep(EVERY);
    }
}

fn projects(app: &AppHandle) -> Vec<Project> {
    lock(&app.state::<Arc<Core>>().folders).projects(&[])
}

/// What goes off now.
fn agenda_now(app: &AppHandle) {
    let agenda = app.state::<Agenda>();
    let fired = agenda.fire();
    if fired.is_empty() {
        return;
    }
    let chat = app.state::<Chat>();
    let mut rang = false;
    for f in fired {
        match f {
            Fired::Ring(due) => {
                rang = true;
                notify::remind(app, &due);
            }
            Fired::Run(item) => {
                // Set in the chat or in Settings, which say who answers.
                let Some(by) = agenda.by() else { continue };
                if let Err(e) = chat.planned(app, by, &item) {
                    log(format!("Agenda: {}", e.0));
                    notify::show(app, tr("What was planned could not be done", "No se pudo hacer lo programado"), &e.0, crate::ui::CHAT);
                }
            }
        }
    }
    chat.push(app);
    if rang {
        crate::engine::push_state(app);
    }
}

// ---------------- the agents ----------------

/// How a folder is called: the project it is in or, if none, its own name.
fn name_of(projects: &[Project], cwd: &str) -> String {
    let cwd = Path::new(cwd);
    let deep = |p: &&Project| p.dirs.iter().chain(&p.parts).filter(|d| within(cwd, d)).map(|d| d.as_os_str().len()).max();
    projects.iter().filter(|p| deep(p).is_some()).max_by_key(deep).map_or_else(|| folder_name(cwd), |p| p.name.clone())
}

/// The user has that folder in front, by the title of the window: there is nothing to tell.
fn in_front(title: &str, names: &[&str]) -> bool {
    let t = title.to_lowercase();
    ["visual studio code", "cursor", "windsurf", "vscodium"].iter().any(|e| t.contains(e)) && names.iter().any(|n| !n.is_empty() && t.contains(&n.to_lowercase()))
}

fn tell_turn(app: &AppHandle, n: &News) {
    let name = name_of(&projects(app), &n.cwd);
    #[cfg(windows)]
    {
        let own = folder_name(Path::new(&n.cwd));
        if crate::win::idle() < AWAY && in_front(&crate::win::front_title(), &[&name, &own]) {
            return;
        }
    }
    let who = n.who.name();
    let title = match (n.what, es()) {
        (What::Ended, true) => format!("{who} terminó · {name}"),
        (What::Ended, false) => format!("{who} has finished · {name}"),
        (What::Asks, true) => format!("{who} te pregunta algo · {name}"),
        (What::Asks, false) => format!("{who} asks you something · {name}"),
        (What::Permit, true) => format!("{who} espera tu permiso · {name}"),
        (What::Permit, false) => format!("{who} waits for your permission · {name}"),
    };
    log(format!("Notification: {title}"));
    notify::show(app, &title, &crate::chat::first_line(&n.text).chars().take(180).collect::<String>(), "agents");
}

// ---------------- the repositories ----------------

fn look_at_repos(app: &AppHandle, told: &mut Told, checker: &mut Checker) {
    let projects = projects(app);
    for f in checker.look(told, &projects, now_ms()) {
        let title = if es() { format!("Fallaron las revisiones de GitHub · {}", f.name) } else { format!("The GitHub checks failed · {}", f.name) };
        log(format!("Notification: {title}"));
        notify::show(app, &title, &format!("{}: {}", f.branch, f.checks), &f.url);
    }
    let now = agenda::now();
    let today = now.date().to_string();
    if told.day == today || agenda::hour(now) < LEFT_FROM || matches!(now.weekday(), Weekday::Sat | Weekday::Sun) {
        return;
    }
    told.day = today;
    // The summary of the morning already says it.
    if app.state::<Agenda>().items().iter().any(|i| i.kind == AgendaKind::Morning) {
        return;
    }
    if let Some(text) = repos::left(told, &repos::states(&projects), now_ms()) {
        notify::show(app, tr("Changes left halfway", "Cambios a medias"), &text, "folders");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn what_the_user_has_in_front_is_not_told() {
        assert!(in_front("main.ts - shop - Visual Studio Code", &["Tienda", "shop"]));
        assert!(!in_front("main.ts - shop - Visual Studio Code", &["web", ""]));
        assert!(!in_front("shop - Google Chrome", &["shop"]));
    }

    #[test]
    fn a_folder_is_called_as_its_project() {
        let p = |n: &str, d: &str| Project { name: n.into(), dirs: vec![PathBuf::from(d)], parts: Vec::new() };
        let all = [p("All", r"C:\p"), p("Shop", r"C:\p\shop")];
        assert_eq!((name_of(&all, r"C:\p\shop\src").as_str(), name_of(&all, r"C:\p\web").as_str(), name_of(&all, r"D:\x\y").as_str()), ("Shop", "All", "y"));
    }
}
