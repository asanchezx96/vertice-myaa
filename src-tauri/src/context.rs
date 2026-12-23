//! What goes before a message of the chat that names a project, so the agent does not spend its
//! first steps finding it out: where its files are, its latest commits and, when the message is
//! about them, what the agents of every project are doing right now.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::agents::{AgentKind, AgentSession, Watcher};
use crate::chat::ChatArea;
use crate::folders::{folder_name, within, Project};
use crate::notebook::fold;
use crate::util::now_ms;

pub fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(dir).args(["-c", "core.quotepath=off"]).args(args).stdin(Stdio::null());
    // Looking at a repository must not get in the way of who is working in it.
    cmd.env("GIT_OPTIONAL_LOCKS", "0");
    let out = crate::cli::hidden(&mut cmd).output().ok().filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The company or group a project is in, by its folders; "" if in none.
pub fn group_of<'a>(dirs: &[PathBuf], groups: &'a [ChatArea]) -> &'a str {
    // Of a workspace what is kept is its file, which is in its folder.
    let is = |entry: &Path| dirs.iter().any(|d| d == entry || (entry.parent() == Some(d.as_path()) && entry.extension().is_some_and(|x| x == "code-workspace")));
    groups.iter().find(|g| g.projects.iter().any(|p| is(Path::new(p)))).map_or("", |g| g.name.as_str())
}

/// The project a folder is in: with one inside another, the inner one.
pub fn project_of<'a>(projects: &'a [Project], dir: &Path) -> Option<&'a Project> {
    let deepest = |p: &&Project| p.dirs.iter().filter(|d| within(dir, d)).map(|d| d.as_os_str().len()).max();
    projects.iter().filter(|p| deepest(p).is_some()).max_by_key(deepest)
}

/// Words that many projects have in their name: they do not tell one from another.
const COMMON: [&str; 16] =
    ["front", "back", "frontend", "backend", "server", "proyecto", "project", "projects", "proyectos", "main", "master", "code", "site", "test", "tests", "desktop"];

fn words(s: &str) -> Vec<String> {
    fold(s).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// The projects that `text` names, or the repositories inside them, by their whole name or by
/// one of its words; best first.
pub fn named(projects: &[Project], text: &str, max: usize) -> Vec<Project> {
    let said = words(text);
    let line = format!(" {} ", said.join(" "));
    let score = |name: &str| {
        let own = words(name);
        if line.contains(&format!(" {} ", own.join(" "))) {
            return 100 + own.len();
        }
        own.iter().filter(|w| w.chars().count() > 3 && !COMMON.contains(&w.as_str()) && said.contains(w)).count()
    };
    let part = |d: &PathBuf| Project { name: folder_name(d), dirs: vec![d.clone()], parts: Vec::new() };
    let all = projects.iter().flat_map(|p| std::iter::once(p.clone()).chain(p.parts.iter().map(part)));
    let mut hits: Vec<(usize, Project)> = all.map(|p| (score(&p.name), p)).filter(|h| h.0 > 0).collect();
    hits.sort_by_key(|h| std::cmp::Reverse(h.0));
    // With one named whole, the ones that only share a word with it are not meant.
    let whole = hits.first().is_some_and(|h| h.0 > 100);
    let mut out: Vec<Project> = Vec::new();
    for (score, p) in hits {
        if (!whole || score > 100) && out.len() < max && !out.iter().any(|o| p.dirs.iter().all(|d| o.dirs.iter().any(|b| within(d, b)))) {
            out.push(p);
        }
    }
    out
}

/// Files that say nothing about the code: pictures, locks, what is built or generated.
fn is_noise(path: &str) -> bool {
    let p = path.to_lowercase();
    let name = p.rsplit('/').next().unwrap_or("");
    let ext = name.rsplit('.').next().unwrap_or("");
    ["png", "jpg", "jpeg", "gif", "webp", "svg", "ico", "pdf", "woff", "woff2", "ttf", "map", "snap", "lock", "mp3", "mp4", "zip", "exe", "dll"].contains(&ext)
        || ["package-lock.json", "pnpm-lock.yaml"].contains(&name)
        || p.split('/').any(|d| ["node_modules", "dist", "build", "migrations", "vendor", "__snapshots__", "generated"].contains(&d))
}

/// The files by folder; only how many there are in each when they do not fit in `max`.
fn tree(files: &str, max: usize) -> String {
    let mut dirs: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for f in files.lines().filter(|f| !f.is_empty() && !is_noise(f)) {
        let (dir, name) = f.rsplit_once('/').unwrap_or((".", f));
        dirs.entry(dir).or_default().push(name);
    }
    let whole: String = dirs.iter().map(|(d, n)| format!("{d}: {}\n", n.join(" "))).collect();
    if whole.len() <= max {
        return whole;
    }
    let mut out = String::new();
    for (d, n) in &dirs {
        let line = format!("{d} ({})\n", n.len());
        if out.len() + line.len() > max {
            out += "…\n";
            break;
        }
        out += &line;
    }
    out
}

/// A map of the project in `max` bytes at most, "" if it has no repository.
pub fn map(project: &Project, max: usize) -> String {
    let repos = if project.parts.is_empty() { &project.dirs } else { &project.parts };
    let each = max / repos.len().max(1);
    let one = |r: &PathBuf| {
        let files = git(r, &["ls-files"])?;
        let log = git(r, &["log", "-10", "--format=%ad %s", "--date=short"]).unwrap_or_default();
        let log: String = log.lines().map(|l| format!("{}\n", l.chars().take(110).collect::<String>())).collect();
        Some(format!("## {}\nLatest commits:\n{log}Files:\n{}\n", r.display(), tree(&files, each.saturating_sub(log.len() + 80))))
    };
    let out: String = std::thread::scope(|s| {
        let runs: Vec<_> = repos.iter().map(|r| s.spawn(move || one(r))).collect();
        runs.into_iter().filter_map(|r| r.join().ok().flatten()).collect()
    });
    if out.is_empty() {
        out
    } else {
        format!("<project_map of=\"{}\">\n{out}</project_map>\n", project.name)
    }
}

/// The question is about agents or sessions.
pub fn about_agents(question: &str) -> bool {
    let q = fold(question);
    q.split(|c: char| !c.is_alphanumeric()).any(|w| ["agent", "sesion", "session", "claude", "codex", "gemini", "antigravity"].iter().any(|k| w.starts_with(k)))
}

fn said(label: &str, text: &str) -> String {
    let t = crate::notebook::hide_secrets(text).split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() {
        String::new()
    } else {
        format!("  {label}: {}\n", t.chars().take(400).collect::<String>())
    }
}

/// The agents with something new during the last hour, each with its project. The questions of
/// the chat itself are nobody's work: they run in `own` or begin with `system`.
pub fn agents_now(projects: &[Project], own: &Path, system: &str) -> String {
    let delta = Watcher::new(1).poll(0);
    let begin: String = system.chars().take(40).collect();
    let mine = |s: &AgentSession| within(Path::new(&s.cwd), own) || s.title.contains(&begin) || s.ask.as_ref().is_some_and(|a| a.text.contains(&begin));
    let mut list: Vec<&AgentSession> = delta.sessions.iter().filter(|s| !mine(s)).collect();
    list.sort_by_key(|s| std::cmp::Reverse(s.last));
    let mut out = String::new();
    for s in list.iter().take(10) {
        let ago = (now_ms() - s.last).max(0) / 60_000;
        let state = if s.done { "has finished its turn" } else { "is working" };
        let place = projects.iter().find(|p| p.dirs.iter().any(|d| within(Path::new(&s.cwd), d))).map_or(s.cwd.as_str(), |p| p.name.as_str());
        out += &format!("- {:?} in {place}, \"{}\": {state}; last seen {ago} min ago\n", s.agent, s.title);
        out += &said("asked", s.ask.as_ref().map_or("", |a| &a.text));
        let last = delta.events.iter().rev().find(|e| e.sid == s.key && matches!(e.kind, AgentKind::Tool | AgentKind::Handoff | AgentKind::Say));
        out += &last.map(|e| said("last step", &format!("{} {}", e.label, e.text))).unwrap_or_default();
        out += &said("last answer", s.reply.as_ref().map_or("", |a| &a.text));
    }
    let none = "No agent has worked during the last hour.\n";
    format!("<agents_now>\n{}</agents_now>\n", if out.is_empty() { none } else { &out })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_by_folder() {
        let files = "src/a.ts\nsrc/b.ts\nREADME.md\nlogo.png\nnode_modules/x/i.js\npackage-lock.json\n";
        assert_eq!(tree(files, 1000), ".: README.md\nsrc: a.ts b.ts\n");
        assert_eq!(tree(files, 25), ". (1)\nsrc (2)\n");
        assert_eq!(tree(files, 8), ". (1)\n…\n");
    }

    #[test]
    fn the_project_a_message_names() {
        let all: Vec<Project> =
            ["shop-web", "shop", "Garden Café", "backend"].iter().map(|n| Project { name: (*n).into(), dirs: vec![Path::new(r"C:\p").join(n)], parts: Vec::new() }).collect();
        let mut all = all;
        all[2].parts = vec![r"C:\p\Garden Café\roses-app".into(), r"C:\p\Garden Café\api".into()];
        let named = |text: &str| named(&all, text, 2).into_iter().map(|p| p.name).collect::<Vec<_>>();
        assert_eq!(named("In Shop, the button fails"), ["shop"]);
        assert_eq!(named("¿dónde está el filtro de shop web?"), ["shop-web", "shop"]);
        assert_eq!(named("what is left in the garden"), ["Garden Café"]);
        assert!(named("the backend of the site, a workshop").contains(&"backend".to_string()), "its whole name");
        // A repository inside a project, but not when the project itself is named.
        assert_eq!(named("roses: the list does not load"), ["roses-app"]);
        assert_eq!(named("the roses of the garden café"), ["Garden Café"]);
        assert!(named("buy milk").is_empty());
    }

    #[test]
    fn the_group_of_a_project() {
        let groups = [ChatArea { name: "Garden".into(), projects: vec![r"C:\p\roses\roses.code-workspace".into(), r"C:\p\web".into()] }];
        let of = |d: &str| group_of(&[PathBuf::from(d)], &groups);
        assert_eq!((of(r"C:\p\roses"), of(r"C:\p\web"), of(r"C:\p"), of(r"C:\p\till")), ("Garden", "Garden", "", ""));
    }

    #[test]
    fn questions_about_agents() {
        assert!(about_agents("¿Qué está haciendo el agente?") && about_agents("qué hizo Codex") && about_agents("¿hay sesiones abiertas?"));
        assert!(!about_agents("¿dónde está el filtro de fechas?"));
    }

    #[test]
    fn a_folder_without_repository_has_no_map() {
        let dir = std::env::temp_dir().join(format!("vertice-map-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(map(&Project { name: "p".into(), dirs: vec![dir.clone()], parts: Vec::new() }, 1000), "");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
