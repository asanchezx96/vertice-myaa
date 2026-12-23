//! What the user did in some days, for when they ask for it or want the report of the week: their
//! commits, what they asked the agents, what they wrote down and, by when there was something
//! going on, about how long each project took. By company or group, as they have them in the app.
//!
//! All of it is read from this computer: the repositories, the transcripts the tools write and
//! the notes.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, TimeZone};
use serde_json::Value;

use crate::agents::{claude_files, one_line};
use crate::chat::ChatArea;
use crate::context::{git, group_of, project_of};
use crate::folders::{folder_name, within, Project};
use crate::notebook::{clip, fold, hide_secrets};
use crate::paths;
use crate::repos;
use crate::turns::prompt;
use crate::usage::read_new_lines;
use crate::util::{iso_to_ms, list_files, mtime_ms};

/// Two things less apart than this are the same stretch of work.
const GAP: i64 = 15 * 60_000;
const COMMITS: usize = 40;
const ASKS: usize = 25;
const MAX: usize = 45_000;

/// What was done in a project.
#[derive(Default, Debug, Clone)]
struct Did {
    commits: Vec<(i64, String)>,
    asks: Vec<(i64, String)>,
    times: Vec<i64>,
}

/// What a transcript has of the days asked for: its folder, when there was something and what
/// the user asked.
#[derive(Default)]
struct Session {
    cwd: String,
    asks: Vec<(i64, String)>,
    times: Vec<i64>,
}

pub fn local(ms: i64) -> Option<NaiveDateTime> {
    chrono::DateTime::from_timestamp_millis(ms).map(|t| t.with_timezone(&chrono::Local).naive_local())
}

/// The start of a day, in ms.
pub fn start(d: NaiveDate) -> i64 {
    let t = d.and_hms_opt(0, 0, 0).expect("midnight");
    chrono::Local.from_local_datetime(&t).earliest().map_or_else(|| t.and_utc().timestamp_millis(), |t| t.timestamp_millis())
}

/// Its words, in small letters and without accents, with a space on each side.
fn plain(text: &str) -> String {
    format!(" {} ", fold(text).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "))
}

/// The days a message asks about, if it asks what the user did.
pub fn asked(text: &str, today: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
    let q = plain(text);
    let any = |list: &[&str]| list.iter().any(|p| q.contains(p));
    let did = [
        " que hice ",
        " que he hecho ",
        " que hicimos ",
        " que trabaje ",
        " he trabajado ",
        " trabaje ",
        " horas trabaj",
        " cuantas horas ",
        " mis horas ",
        " reporte de ",
        " informe de ",
        " mi reporte ",
        " mi informe ",
        " what did i do ",
        " what i did ",
        " what have i done ",
        " i worked ",
        " did i work ",
        " have i worked ",
        " my hours ",
        " how many hours ",
        " timesheet ",
        " report of ",
        " my report ",
    ];
    any(&did).then(|| days(text, today).unwrap_or((today, today)))
}

/// The days a message speaks of, if it says any.
pub fn days(text: &str, today: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
    let q = plain(text);
    let any = |list: &[&str]| list.iter().any(|p| q.contains(p));
    let monday = today - Duration::days(i64::from(today.weekday().num_days_from_monday()));
    let first = today.with_day(1)?;
    let days = |n: i64| Some((today - Duration::days(n), today));
    // "The last 10 days".
    let words: Vec<&str> = q.split_whitespace().collect();
    if let Some(n) = words.windows(2).find(|w| ["dias", "days"].contains(&w[1])).and_then(|w| w[0].parse::<i64>().ok()) {
        return days(n.clamp(1, 92) - 1);
    }
    if any(&[" semana pasada ", " last week "]) {
        return Some((monday - Duration::days(7), monday - Duration::days(1)));
    }
    if any(&[" mes pasado ", " last month "]) {
        let end = first - Duration::days(1);
        return Some((end.with_day(1)?, end));
    }
    if any(&[" semana ", " week ", " semanal ", " weekly "]) {
        return Some((monday, today));
    }
    if any(&[" mes ", " month ", " mensual ", " monthly "]) {
        return Some((first, today));
    }
    if any(&[" ayer ", " yesterday "]) {
        return Some((today - Duration::days(1), today - Duration::days(1)));
    }
    // "On Monday": the last one.
    let names =
        [["lunes", "monday"], ["martes", "tuesday"], ["miercoles", "wednesday"], ["jueves", "thursday"], ["viernes", "friday"], ["sabado", "saturday"], ["domingo", "sunday"]];
    if let Some(n) = names.iter().position(|n| n.iter().any(|d| words.contains(d))) {
        let back = (i64::from(today.weekday().num_days_from_monday()) - n as i64).rem_euclid(7);
        let day = today - Duration::days(back);
        return Some((day, day));
    }
    any(&[" hoy ", " today "]).then_some((today, today))
}

/// How long there was something going on, in minutes.
fn active(times: &mut [i64]) -> i64 {
    times.sort_unstable();
    times.windows(2).map(|w| w[1] - w[0]).filter(|g| *g < GAP).sum::<i64>() / 60_000
}

fn lasted(minutes: i64) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// The value of the first `"timestamp":"…"` of a line, without reading all of it.
fn stamp(line: &str) -> Option<i64> {
    let at = line.find(r#""timestamp":""#)? + 13;
    iso_to_ms(line.get(at..)?.split('"').next()?)
}

fn claude_session(file: &Path, (from, to): (i64, i64)) -> Session {
    let mut s = Session::default();
    let mut programs = false;
    read_new_lines(file, 0, |l| {
        let user = l.contains(r#""type":"user""#);
        if programs || !(user || l.contains(r#""type":"assistant""#)) {
            return;
        }
        let Some(at) = stamp(l).filter(|t| (from..to).contains(t)) else { return };
        s.times.push(at);
        if s.cwd.is_empty() || (user && !l.contains("\"tool_use_id\"")) {
            let Ok(o) = serde_json::from_str::<Value>(l) else { return };
            // Launched by a program, as the chat does.
            programs = o["entrypoint"].as_str().is_some_and(|e| e.starts_with("sdk"));
            if let Some(d) = o["cwd"].as_str() {
                s.cwd = d.into();
            }
            if let Some(t) = prompt(&o) {
                s.asks.push((at, one_line(&hide_secrets(t), 160)));
            }
        }
    });
    if programs {
        return Session::default();
    }
    s
}

fn codex_session(file: &Path, (from, to): (i64, i64)) -> Session {
    let mut s = Session::default();
    let mut launched = false;
    read_new_lines(file, 0, |l| {
        let head = l.get(..200).unwrap_or(l);
        if head.contains("\"session_meta\"") {
            let Ok(o) = serde_json::from_str::<Value>(l) else { return };
            let p = &o["payload"];
            s.cwd = p["cwd"].as_str().unwrap_or("").into();
            launched = p["source"] == "exec" || p["source"].is_object() || p["originator"] == "codex_exec";
            return;
        }
        let Some(at) = stamp(head).filter(|t| (from..to).contains(t)) else { return };
        s.times.push(at);
        if !launched && head.contains("\"event_msg\"") && l.len() < 200_000 && l.contains("UserMessage") {
            let Ok(o) = serde_json::from_str::<Value>(l) else { return };
            let it = &o["payload"]["item"];
            if it["type"] == "UserMessage" {
                let text: Vec<&str> = it["content"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).collect();
                s.asks.push((at, one_line(&hide_secrets(&text.join(" ")), 160)));
            }
        }
    });
    s
}

/// What was asked to the agents and when they were at it.
fn sessions(span: (i64, i64)) -> Vec<Session> {
    // Not written since then: it has nothing of those days.
    let recent = |f: &PathBuf| mtime_ms(f).is_some_and(|m| m >= span.0);
    let mut seen = BTreeSet::new();
    let mut files: Vec<(bool, PathBuf)> = claude_files().into_iter().filter(|f| f.2.is_none() && seen.insert(f.0.clone())).map(|f| f.1).filter(recent).map(|f| (true, f)).collect();
    for root in std::iter::once(paths::get().codex_sessions[0].clone()).chain(paths::in_profiles("codex/sessions")) {
        let mut list = Vec::new();
        list_files(&root, &|n| n.ends_with(".jsonl"), &mut list);
        files.extend(list.into_iter().filter(|f| recent(f) && seen.insert(folder_name(f))).map(|f| (false, f)));
    }
    repos::each(&files, |(claude, f)| if *claude { claude_session(f, span) } else { codex_session(f, span) })
}

/// The commits of the user in a repository.
fn commits(dir: &Path, (from, to): (i64, i64)) -> Vec<(i64, String)> {
    let Some(emails) = git(dir, &["config", "--get-all", "user.email"]) else { return Vec::new() };
    let mut args: Vec<String> = ["log", "--all", "--no-merges", "-F", "--format=%ct%x09%s"].map(String::from).into();
    args.push(format!("--since={}", from / 1000));
    args.push(format!("--until={}", to / 1000));
    args.extend(emails.lines().filter(|e| !e.trim().is_empty()).map(|e| format!("--author={}", e.trim())));
    let out = git(dir, &args.iter().map(String::as_str).collect::<Vec<_>>()).unwrap_or_default();
    let mut seen = BTreeSet::new();
    let mut list: Vec<(i64, String)> = out.lines().filter_map(|l| l.split_once('\t')).filter_map(|(t, s)| Some((t.parse::<i64>().ok()? * 1000, s.to_string()))).collect();
    // One brought to another branch is the same work.
    list.retain(|c| (from..to).contains(&c.0) && seen.insert(c.1.clone()));
    list.sort_by_key(|c| c.0);
    list
}

fn listed(title: &str, list: &[(i64, String)], max: usize) -> String {
    if list.is_empty() {
        return String::new();
    }
    let line = |(at, text): &(i64, String)| format!("- {} {}\n", local(*at).map(|t| t.format("%m-%d %H:%M").to_string()).unwrap_or_default(), one_line(text, 160));
    let more = if list.len() > max { format!("- … and {} more\n", list.len() - max) } else { String::new() };
    format!("{title} ({}):\n{}{more}", list.len(), list.iter().take(max).map(line).collect::<String>())
}

/// What the user did from one day to another, both included, for the agent. `own`: where the chat
/// itself works. `notes`: what was written down those days.
pub fn told(projects: &[Project], groups: &[ChatArea], own: &Path, from: NaiveDate, to: NaiveDate, notes: &str) -> String {
    let begun = std::time::Instant::now();
    let span = (start(from), start(to + Duration::days(1)));
    let mut all: BTreeMap<(String, String), Did> = BTreeMap::new();
    let (talks, work) = std::thread::scope(|s| {
        let talks = s.spawn(|| sessions(span));
        let list: Vec<(&Project, &PathBuf)> = projects.iter().flat_map(|p| repos::of(p).iter().map(move |d| (p, d))).collect();
        let work: Vec<_> = list.iter().map(|l| l.0).zip(repos::each(&list, |(_, d)| commits(d, span))).collect();
        (talks.join().unwrap_or_default(), work)
    });
    let key = |p: &Project| (group_of(&p.dirs, groups).to_string(), p.name.clone());
    for (p, list) in work.into_iter().filter(|w| !w.1.is_empty()) {
        let d = all.entry(key(p)).or_default();
        d.commits.extend(list);
    }
    // With a company chosen, only what is of its projects.
    for s in talks.into_iter().filter(|s| !s.times.is_empty() && !within(Path::new(&s.cwd), own)) {
        let Some(p) = project_of(projects, Path::new(&s.cwd)) else { continue };
        let d = all.entry(key(p)).or_default();
        d.asks.extend(s.asks);
        d.times.extend(s.times);
    }
    let mut out = String::new();
    let mut groups_of: Vec<&String> = all.keys().map(|k| &k.0).collect();
    groups_of.dedup();
    for g in groups_of {
        let own: Vec<(&String, &Did)> = all.iter().filter(|a| a.0 .0 == *g).map(|(k, d)| (&k.1, d)).collect();
        let mut times: Vec<i64> = own.iter().flat_map(|o| o.1.times.iter().copied()).collect();
        out += &format!("## {} — about {} in all\n", if g.is_empty() { "Without a company or group" } else { g }, lasted(active(&mut times)));
        for (name, d) in own {
            let mut d = d.clone();
            d.asks.sort_by_key(|a| a.0);
            d.commits.sort_by_key(|a| a.0);
            let days: BTreeSet<NaiveDate> = d.times.iter().chain(d.commits.iter().map(|c| &c.0)).filter_map(|t| local(*t)).map(|t| t.date()).collect();
            out += &format!("### {name} — about {}, on {}\n", lasted(active(&mut d.times)), days.iter().map(|d| d.format("%m-%d").to_string()).collect::<Vec<_>>().join(", "));
            out += &listed("Commits", &d.commits, COMMITS);
            out += &listed("Asked to the agents", &d.asks, ASKS);
        }
    }
    if out.is_empty() {
        out = "There are no commits of the user nor work of their agents in those days.\n".into();
    }
    crate::util::log(format!("Chat: what was done from {from} to {to} read in {:.1} s", begun.elapsed().as_secs_f64()));
    let cut = clip(&out, MAX);
    let notes = if notes.is_empty() { String::new() } else { format!("Written in the notes through the chat:\n{notes}\n") };
    format!(
        "<activity from=\"{from}\" to=\"{to}\" note=\"what the user did; the times are an estimate, from when their agents had something going on, and two projects at the same time count once in the total: say that they are an estimate if you give them\">\n{cut}{}{notes}</activity>\n",
        if cut.len() < out.len() { "\n[…]\n" } else { "" }
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn d(m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, day).unwrap()
    }

    #[test]
    fn the_days_that_are_asked_for() {
        // A Wednesday.
        let of = |q: &str| asked(q, d(12, 23));
        assert_eq!(of("¿Qué hice hoy?"), Some((d(12, 23), d(12, 23))));
        assert_eq!(of("hazme un reporte de la semana por empresa"), Some((d(12, 21), d(12, 23))));
        assert_eq!(of("qué hice la semana pasada"), Some((d(12, 14), d(12, 20))));
        assert_eq!(of("cuántas horas trabajé este mes"), Some((d(12, 1), d(12, 23))));
        assert_eq!(of("What did I do last month?"), Some((d(11, 1), d(11, 30))));
        assert_eq!(of("what have I done in the last 10 days"), Some((d(12, 14), d(12, 23))));
        assert_eq!(of("¿en qué trabajé ayer?"), Some((d(12, 22), d(12, 22))));
        assert_eq!(of("qué hice el viernes"), Some((d(12, 18), d(12, 18))));
        assert_eq!(of("¿qué hice el miércoles?"), Some((d(12, 23), d(12, 23))));
        assert_eq!(of("recuérdame a las 3 pagar la semana"), None);
        assert_eq!(of("¿qué hace el botón?"), None);
    }

    #[test]
    fn how_long_there_was_something() {
        let m = |n: i64| n * 60_000;
        assert_eq!(active(&mut [m(200), m(0), m(10), m(20), m(205)]), 25, "the hours in between do not count");
        assert_eq!((active(&mut []), lasted(25), lasted(125)), (0, "25 min".into(), "2 h 5 min".into()));
    }

    #[test]
    fn what_a_transcript_has() {
        let dir = std::env::temp_dir().join(format!("vertice-activity-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let t = |h: i64| chrono::DateTime::from_timestamp_millis(start(d(12, 23)) + h * 3_600_000).unwrap().to_rfc3339();
        let user = |h, text: &str| {
            json!({"parentUuid":null,"type":"user","message":{"role":"user","content":text},"timestamp":t(h),"cwd":"C:\\p\\shop","entrypoint":"claude-vscode"}).to_string()
        };
        let f = dir.join("a.jsonl");
        let lines = [
            user(-5, "yesterday"),
            user(9, "fix   the till, password: hunter22"),
            json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"x","content":"ok"}]},"timestamp":t(10),"cwd":"C:\\p\\shop"}).to_string(),
            user(11, "<command-name>/compact</command-name>"),
            json!({"type":"assistant","message":{"content":[]},"timestamp":t(12),"cwd":"C:\\p\\shop"}).to_string(),
        ];
        std::fs::write(&f, lines.join("\n") + "\n").unwrap();
        let span = (start(d(12, 23)), start(d(12, 24)));
        let s = claude_session(&f, span);
        assert_eq!((s.cwd.as_str(), s.times.len(), s.asks.len()), ("C:\\p\\shop", 4, 1));
        assert!(s.asks[0].1.starts_with("fix the till, password: ") && !s.asks[0].1.contains("hunter22"), "{:?}", s.asks);
        std::fs::write(&f, user(9, "x").replace("claude-vscode", "sdk-cli") + "\n").unwrap();
        assert!(claude_session(&f, span).times.is_empty(), "a program asked for it");
        let f = dir.join("b.jsonl");
        // As Codex writes it: the time goes first.
        let first = |h: i64, kind: &str, p: Value| format!("{{\"timestamp\":\"{}\",\"type\":\"{kind}\",\"payload\":{p}}}", t(h));
        std::fs::write(
            &f,
            [
                first(8, "session_meta", json!({"cwd":"C:\\p\\web","source":"vscode"})),
                first(9, "event_msg", json!({"type":"item_completed","item":{"type":"UserMessage","content":[{"type":"text","text":"the menu"}]}})),
            ]
            .join("\n")
                + "\n",
        )
        .unwrap();
        let s = codex_session(&f, span);
        assert_eq!((s.cwd.as_str(), s.asks[0].1.as_str(), s.times.len()), ("C:\\p\\web", "the menu", 1));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_commits_of_the_user() {
        let dir = std::env::temp_dir().join(format!("vertice-commits-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let run = |args: &[&str]| git(&dir, args).expect("git");
        run(&["init", "-q", "-b", "main"]);
        run(&["config", "user.email", "ana@example.com"]);
        run(&["config", "user.name", "Ana"]);
        run(&["config", "commit.gpgsign", "false"]);
        run(&["commit", "-q", "--allow-empty", "-m", "Add the till"]);
        run(&["commit", "-q", "--allow-empty", "-m", "Not mine", "--author=Luis <luis@example.com>"]);
        let now = crate::util::now_ms();
        let list = commits(&dir, (now - 3_600_000, now + 3_600_000));
        assert_eq!(list.iter().map(|c| c.1.as_str()).collect::<Vec<_>>(), ["Add the till"]);
        assert!(commits(&dir, (now - 7_200_000, now - 3_600_000)).is_empty());
        let p = Project { name: "Till".into(), dirs: vec![dir.clone()], parts: Vec::new() };
        let groups = [ChatArea { name: "Shop".into(), projects: vec![dir.display().to_string()] }];
        let s = told(&[p], &groups, Path::new(r"C:\own"), chrono::Local::now().date_naive() - Duration::days(1), chrono::Local::now().date_naive(), "- paid\n");
        assert!(s.contains("## Shop — about ") && s.contains("### Till") && s.contains("Commits (1):\n- ") && s.contains(" Add the till\n") && s.contains("- paid"), "{s}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
