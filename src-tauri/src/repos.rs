//! How the repositories of the added projects are: what was changed and not committed, what was
//! committed and not pushed, and the checks of GitHub of what has just been pushed. The chat gets
//! it when it is asked about them, and the watcher (watch.rs) tells what was left halfway for days
//! or fails.
//!
//! The checks are asked with `gh`, the program of GitHub, if the user has it: with the session it
//! has, which Vértice neither sees nor changes, and only about what they have pushed from here.
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::chat::ChatArea;
use crate::cli::hidden;
use crate::context::{git, group_of};
use crate::filing::shown;
use crate::folders::{folder_name, parse_git, Project};
use crate::i18n::es;
use crate::notebook::fold;
use crate::util::mtime_ms;

const DAY: i64 = 86_400_000;
/// Something not touched for this long was left behind.
const LEFT_AFTER: i64 = 2 * DAY;
/// The same repository is told again after this long.
const AGAIN_AFTER: i64 = 7 * DAY;
/// Checks are looked at for this long after a push.
const PUSH_FRESH: i64 = 2 * 3_600_000;
/// Repositories looked at at the same time.
const AT_ONCE: usize = 8;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RepoState {
    pub name: String,
    pub path: PathBuf,
    pub group: Vec<PathBuf>,
    pub branch: String,
    /// Files changed or new, and when the last one was.
    pub changes: u32,
    pub changed_at: Option<i64>,
    /// Commits that are in no remote, and when the last one was. None if it has no remote.
    pub ahead: Option<u32>,
    pub committed_at: Option<i64>,
}

/// The repositories of a project.
pub fn of(p: &Project) -> &[PathBuf] {
    if p.parts.is_empty() {
        &p.dirs
    } else {
        &p.parts
    }
}

/// The files of `git status --porcelain=v2`.
fn changed(status: &str) -> impl Iterator<Item = &str> {
    status.lines().filter_map(|l| {
        let path = match l.split(' ').next()? {
            "1" => l.splitn(9, ' ').nth(8)?,
            "2" => l.splitn(10, ' ').nth(9)?.split('\t').next()?,
            "u" => l.splitn(11, ' ').nth(10)?,
            "?" => l.get(2..)?,
            _ => return None,
        };
        Some(path.trim_matches('"'))
    })
}

fn state(name: String, group: Vec<PathBuf>, dir: &Path) -> Option<RepoState> {
    if !dir.join(".git").exists() {
        return None;
    }
    let status = git(dir, &["status", "--porcelain=v2", "--branch"])?;
    let g = parse_git(&status);
    let changed_at = changed(&status).take(500).filter_map(|f| mtime_ms(&dir.join(f))).max();
    let remote = git(dir, &["remote"]).is_some_and(|r| !r.trim().is_empty());
    let times: Option<Vec<i64>> =
        remote.then(|| git(dir, &["log", "--format=%ct", "-200", "HEAD", "--not", "--remotes"]).unwrap_or_default().lines().filter_map(|t| t.parse::<i64>().ok()).collect());
    Some(RepoState {
        name,
        path: dir.to_path_buf(),
        group,
        branch: g.branch,
        changes: g.changes,
        changed_at,
        ahead: times.as_ref().map(|t| t.len() as u32),
        committed_at: times.and_then(|t| t.into_iter().max()).map(|s| s * 1000),
    })
}

/// Does `f` with each one, some at the same time, and returns what they gave in their order.
pub fn each<T: Sync, R: Send>(list: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let mut out = Vec::new();
    for some in list.chunks(AT_ONCE) {
        std::thread::scope(|s| {
            let f = &f;
            let runs: Vec<_> = some.iter().map(|x| s.spawn(move || f(x))).collect();
            out.extend(runs.into_iter().filter_map(|r| r.join().ok()));
        });
    }
    out
}

/// How every repository is now. Each folder once, though it is in several projects.
pub fn states(projects: &[Project]) -> Vec<RepoState> {
    let mut list: Vec<(String, Vec<PathBuf>, &PathBuf)> = Vec::new();
    for p in projects {
        for d in of(p) {
            if !list.iter().any(|l| l.2 == d) {
                let own = folder_name(d);
                let name = if p.parts.is_empty() || fold(&own) == fold(&p.name) { p.name.clone() } else { format!("{} / {own}", p.name) };
                list.push((name, p.dirs.clone(), d));
            }
        }
    }
    each(&list, |(name, dirs, d)| state(name.clone(), dirs.clone(), d)).into_iter().flatten().collect()
}

/// The message is about what is or is not in the repositories.
pub fn asked(text: &str) -> bool {
    let q = fold(text);
    let word = q
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| ["commit", "push", "repositor", "github", "branch", "merge"].iter().any(|k| w.starts_with(k)) || ["git", "repo", "repos", "rama", "ramas"].contains(&w));
    word || ["sin subir", "por subir", "falta subir", "faltan subir", "sin confirmar", "uncommitted", "unpushed"].iter().any(|p| q.contains(p))
}

fn day(ms: Option<i64>) -> Option<NaiveDate> {
    chrono::DateTime::from_timestamp_millis(ms?).map(|t| t.with_timezone(&chrono::Local).date_naive())
}

/// How they are, for the agent.
pub fn told(states: &[RepoState], groups: &[ChatArea]) -> String {
    // What is halfway, what is all pushed and what has nowhere to be pushed to.
    let mut by: BTreeMap<&str, (String, Vec<&str>, Vec<&str>)> = BTreeMap::new();
    for r in states {
        let on = by.entry(group_of(&r.group, groups)).or_default();
        let last = |t| day(t).map(|d| format!(", the last on {d}")).unwrap_or_default();
        let mut what = Vec::new();
        if r.changes > 0 {
            what.push(format!("{} files changed and not committed{}", r.changes, last(r.changed_at)));
        }
        if let Some(n) = r.ahead.filter(|n| *n > 0) {
            what.push(format!("{n} commits not pushed{}", last(r.committed_at)));
        }
        if r.ahead.is_none() {
            on.2.push(&r.name);
        }
        if what.is_empty() {
            if r.ahead.is_some() {
                on.1.push(&r.name);
            }
        } else {
            on.0 += &format!("- {} (branch {}): {}\n", r.name, r.branch, what.join("; "));
        }
    }
    let mut s = String::new();
    for (group, (some, clean, alone)) in by {
        s += &format!("## {}\n{some}", if group.is_empty() { "Without a company or group" } else { group });
        if !clean.is_empty() {
            s += &format!("Everything committed and pushed: {}\n", clean.join(", "));
        }
        if !alone.is_empty() {
            s += &format!("With no remote, so what is committed is only on this computer: {}\n", alone.join(", "));
        }
    }
    format!("<repositories note=\"how the repositories of the user are right now\">\n{}</repositories>\n", if s.is_empty() { "None of the projects has one.\n" } else { &s })
}

// ---------------- what was left halfway ----------------

/// What the watcher has already told, in watch.json.
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Told {
    /// Path of a repository → when it was last told.
    left: BTreeMap<String, i64>,
    /// The day the repositories were last looked at.
    pub day: String,
    /// Pushes whose checks have ended or need no more looking.
    seen: Vec<String>,
}

fn list_of(states: &[&RepoState]) -> String {
    let one = |r: &&RepoState| {
        let on = |t| day(t).map(shown).unwrap_or_default();
        let (n, a) = (r.changes, r.ahead.unwrap_or(0));
        let files = if es() {
            format!("{n} {} sin confirmar desde el {}", if n == 1 { "archivo" } else { "archivos" }, on(r.changed_at))
        } else {
            format!("{n} {} not committed since {}", if n == 1 { "file" } else { "files" }, on(r.changed_at))
        };
        let commits = if es() {
            format!("{a} {} sin subir desde el {}", if a == 1 { "commit" } else { "commits" }, on(r.committed_at))
        } else {
            format!("{a} {} not pushed since {}", if a == 1 { "commit" } else { "commits" }, on(r.committed_at))
        };
        let what: Vec<String> = [(n > 0).then_some(files), (a > 0).then_some(commits)].into_iter().flatten().collect();
        format!("{}: {}", r.name, what.join(", "))
    };
    let mut s = states.iter().take(4).map(one).collect::<Vec<_>>().join("\n");
    if states.len() > 4 {
        s += &if es() { format!("\ny {} más", states.len() - 4) } else { format!("\nand {} more", states.len() - 4) };
    }
    s
}

/// What has been left halfway for days and has not been told lately, as a notice.
pub fn left(told: &mut Told, states: &[RepoState], now: i64) -> Option<String> {
    let old = |r: &&RepoState| {
        let last = r.changed_at.filter(|_| r.changes > 0).max(r.committed_at.filter(|_| r.ahead.is_some_and(|a| a > 0)));
        last.is_some_and(|t| now - t > LEFT_AFTER)
    };
    let key = |r: &RepoState| r.path.display().to_string();
    let halfway: Vec<&RepoState> = states.iter().filter(old).collect();
    // Once it is in order, the next time is a new one.
    told.left.retain(|k, _| halfway.iter().any(|r| key(r) == *k));
    let fresh: Vec<&RepoState> = halfway.into_iter().filter(|r| told.left.get(&key(r)).is_none_or(|t| now - t > AGAIN_AFTER)).collect();
    if fresh.is_empty() {
        return None;
    }
    for r in &fresh {
        told.left.insert(key(r), now);
    }
    Some(list_of(&fresh))
}

// ---------------- the checks of what was pushed ----------------

#[derive(Clone, Debug, PartialEq)]
pub struct Push {
    pub name: String,
    pub dir: PathBuf,
    remote: String,
    pub branch: String,
    pub sha: String,
    pub at: i64,
}

/// The last push of a branch, by the last line of its log.
fn last_push(log: &str) -> Option<(String, i64)> {
    let (head, what) = log.lines().rfind(|l| !l.is_empty())?.split_once('\t')?;
    if what.trim() != "update by push" {
        return None;
    }
    let mut words = head.rsplit(' ');
    let at = words.nth(1)?.parse::<i64>().ok()?;
    let sha = head.split(' ').nth(1)?;
    (sha.len() >= 40 && sha.chars().all(|c| c.is_ascii_hexdigit())).then(|| (sha.to_string(), at * 1000))
}

/// What was pushed from this computer not long ago. It only reads what git writes down.
fn pushes(projects: &[Project], now: i64) -> Vec<Push> {
    let mut out: Vec<Push> = Vec::new();
    for p in projects {
        for dir in of(p) {
            let logs = dir.join(".git").join("logs").join("refs").join("remotes");
            let mut files = Vec::new();
            crate::util::list_files(&logs, &|_| true, &mut files);
            for f in files {
                if mtime_ms(&f).is_none_or(|t| now - t > PUSH_FRESH) {
                    continue;
                }
                let Some((sha, at)) = std::fs::read_to_string(&f).ok().and_then(|l| last_push(&l)).filter(|p| now - p.1 < PUSH_FRESH) else { continue };
                let rel = f.strip_prefix(&logs).map(|r| r.to_string_lossy().replace('\\', "/")).unwrap_or_default();
                let Some((remote, branch)) = rel.split_once('/') else { continue };
                if !out.iter().any(|o| o.sha == sha) {
                    out.push(Push { name: p.name.clone(), dir: dir.clone(), remote: remote.into(), branch: branch.into(), sha, at });
                }
            }
        }
    }
    out
}

/// "owner/repo" and the host of the address of a remote.
fn address(url: &str) -> Option<(String, String)> {
    let u = url.trim().trim_end_matches('/').trim_end_matches(".git");
    let rest = u.split_once("://").map(|x| x.1);
    let (host, path) = match rest {
        Some(r) => r.split_once('/')?,
        None => u.split_once(':')?,
    };
    let host = host.rsplit('@').next()?.split(':').next()?;
    let ok = |s: &str| !s.is_empty() && !s.starts_with('-') && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    let (owner, repo) = path.split_once('/')?;
    (ok(host) && ok(owner) && ok(repo)).then(|| (host.to_lowercase(), format!("{owner}/{repo}")))
}

/// "owner/repo" of a remote if it is of GitHub. A name of ssh's settings may stand for it.
fn github(dir: &Path, remote: &str) -> Option<String> {
    let (host, repo) = address(&git(dir, &["remote", "get-url", remote])?)?;
    if host == "github.com" || host == "ssh.github.com" {
        return Some(repo);
    }
    if host.contains('.') {
        return None;
    }
    let out = hidden(Command::new("ssh").args(["-G", &host]).stdin(Stdio::null())).output().ok()?;
    let real = String::from_utf8_lossy(&out.stdout).lines().find_map(|l| l.strip_prefix("hostname ").map(|h| h.trim().to_lowercase()))?;
    ["github.com", "ssh.github.com"].contains(&real.as_str()).then_some(repo)
}

#[derive(Debug, PartialEq)]
enum Checks {
    /// There are none, for now.
    None,
    Going,
    Good,
    /// Which ones and where to see it.
    Bad(String, String),
}

fn read_checks(runs: &Value) -> Checks {
    let runs = runs.as_array().map(Vec::as_slice).unwrap_or_default();
    if runs.is_empty() {
        return Checks::None;
    }
    let bad: Vec<&Value> = runs.iter().filter(|r| ["failure", "timed_out", "startup_failure"].contains(&r["conclusion"].as_str().unwrap_or(""))).collect();
    if let Some(first) = bad.first() {
        let names: Vec<&str> = bad.iter().filter_map(|r| r["workflowName"].as_str()).collect();
        return Checks::Bad(names.join(", "), first["url"].as_str().unwrap_or("").to_string());
    }
    if runs.iter().all(|r| r["status"] == "completed") {
        Checks::Good
    } else {
        Checks::Going
    }
}

#[derive(Default)]
pub struct Checker {
    /// Pushes being looked at, by their commit: when to look again.
    next: HashMap<String, i64>,
    /// `gh` is not installed, or has no session.
    off: bool,
}

/// Checks that failed.
#[derive(Debug, PartialEq)]
pub struct Failed {
    pub name: String,
    pub branch: String,
    pub checks: String,
    pub url: String,
}

impl Checker {
    /// Looks at what was pushed and tells the checks that have failed, each push once.
    pub fn look(&mut self, told: &mut Told, projects: &[Project], now: i64) -> Vec<Failed> {
        let mut out = Vec::new();
        if self.off {
            return out;
        }
        for p in pushes(projects, now) {
            if told.seen.contains(&p.sha) || self.next.get(&p.sha).is_some_and(|t| now < *t) {
                continue;
            }
            // GitHub takes a while to start them.
            if now - p.at < 60_000 {
                continue;
            }
            self.next.insert(p.sha.clone(), now + 120_000);
            let found = match github(&p.dir, &p.remote) {
                Some(repo) => match gh(&repo, &p.sha) {
                    Ok(runs) => read_checks(&runs),
                    Err(true) => {
                        self.off = true;
                        return out;
                    }
                    Err(false) => Checks::Good, // it is not seen with the session there is
                },
                None => Checks::Good,
            };
            let ended = match found {
                Checks::Going => false,
                Checks::None => now - p.at > 10 * 60_000,
                Checks::Good => true,
                Checks::Bad(checks, url) => {
                    out.push(Failed { name: p.name, branch: p.branch, checks, url });
                    true
                }
            };
            if ended {
                self.next.remove(&p.sha);
                told.seen.push(p.sha);
                let extra = told.seen.len().saturating_sub(100);
                told.seen.drain(..extra);
            }
        }
        out
    }
}

/// The runs of a commit. `Err(true)`: there is no `gh` to ask with.
fn gh(repo: &str, sha: &str) -> Result<Value, bool> {
    let out = hidden(Command::new("gh").args(["run", "list", "-R", repo, "--commit", sha, "--limit", "20", "--json", "status,conclusion,workflowName,url"]).stdin(Stdio::null()))
        .output()
        .map_err(|_| true)?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(err.contains("gh auth login"));
    }
    serde_json::from_slice(&out.stdout).map_err(|_| false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn repo(name: &str, changes: u32, changed_at: i64, ahead: u32, committed_at: i64) -> RepoState {
        RepoState {
            name: name.into(),
            path: Path::new(r"C:\p").join(name),
            group: vec![Path::new(r"C:\p").join(name)],
            branch: "main".into(),
            changes,
            changed_at: (changes > 0).then_some(changed_at),
            ahead: Some(ahead),
            committed_at: (ahead > 0).then_some(committed_at),
        }
    }

    #[test]
    fn files_of_the_status() {
        let s = "# branch.head main\n1 .M N... 100644 100644 100644 a b src/my file.rs\n2 R. N... 100644 100644 100644 a b R100 new.rs\told.rs\nu UU N... 1 2 3 4 a b c both.rs\n? \"a b/\"\n";
        assert_eq!(changed(s).collect::<Vec<_>>(), ["src/my file.rs", "new.rs", "both.rs", "a b/"]);
    }

    #[test]
    fn a_repository_as_it_is() {
        let dir = std::env::temp_dir().join(format!("vertice-repo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(state("x".into(), Vec::new(), &dir).is_none(), "it is not one");
        let run = |args: &[&str]| git(&dir, &[&["-c", "user.name=Test", "-c", "user.email=test@example.com", "-c", "commit.gpgsign=false"], args].concat()).expect("git");
        run(&["init", "-q", "-b", "main"]);
        std::fs::write(dir.join("a.txt"), "a").unwrap();
        run(&["add", "."]);
        run(&["commit", "-q", "-m", "one"]);
        std::fs::write(dir.join("b.txt"), "b").unwrap();
        let s = state("x".into(), Vec::new(), &dir).unwrap();
        assert!(s.changes == 1 && s.changed_at.is_some() && s.ahead.is_none(), "nowhere to push it: {s:?}");
        run(&["remote", "add", "origin", "https://example.com/a/b.git"]);
        let s = state("x".into(), Vec::new(), &dir).unwrap();
        assert!(s.ahead == Some(1) && s.committed_at.is_some(), "{s:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_was_left_is_told_once_a_week() {
        let now = 100 * DAY;
        let mut told = Told::default();
        let all = [repo("shop", 3, now - 5 * DAY, 0, 0), repo("till", 1, now - 1000, 2, now - 9 * DAY), repo("web", 0, 0, 2, now - 3 * DAY), repo("fine", 0, 0, 0, 0)];
        let s = left(&mut told, &all, now).unwrap();
        assert!(s.contains("shop: 3 files not committed since") && s.contains("web: 2 commits not pushed since"), "{s}");
        assert!(!s.contains("till") && !s.contains("fine"), "it is being worked on");
        assert!(left(&mut told, &all, now + DAY).is_none());
        assert!(left(&mut told, &all, now + 8 * DAY).is_some());
        // In order, and later left again.
        assert!(left(&mut told, &[repo("shop", 0, 0, 0, 0)], now + 8 * DAY).is_none());
        assert!(left(&mut told, &[repo("shop", 1, now, 0, 0)], now + 9 * DAY).is_some());
    }

    #[test]
    fn how_they_are_told_by_group() {
        let groups = [ChatArea { name: "Garden".into(), projects: vec![r"C:\p\roses".into()] }];
        let s = told(&[repo("roses", 2, 0, 1, 0), repo("web", 0, 0, 0, 0)], &groups);
        assert!(s.contains("## Garden\n- roses (branch main): 2 files changed and not committed, the last on ") && s.contains("; 1 commits not pushed"), "{s}");
        assert!(s.contains("## Without a company or group\nEverything committed and pushed: web\n"), "{s}");
        let alone = RepoState { ahead: None, ..repo("books", 0, 0, 0, 0) };
        let s = told(&[alone], &groups);
        assert!(s.contains("only on this computer: books\n") && !s.contains("and pushed"), "{s}");
        assert!(told(&[], &groups).contains("None of the projects"));
        assert!(asked("¿Qué proyectos tienen cambios sin subir?") && asked("what is not pushed?") && asked("en qué rama está") && !asked("sube el precio de la tienda"));
    }

    #[test]
    fn what_was_pushed_and_where() {
        let sha = "a".repeat(40);
        let line = |what: &str| format!("{} {sha} Ana Ruiz <a@b.c> 1700000000 -0600\t{what}\n", "0".repeat(40));
        assert_eq!(last_push(&(line("fetch origin: fast-forward") + &line("update by push"))), Some((sha.clone(), 1_700_000_000_000)));
        assert_eq!(last_push(&(line("update by push") + &line("fetch origin: fast-forward"))), None);
        let of = |u: &str| address(u).map(|a| format!("{} {}", a.0, a.1)).unwrap_or_default();
        assert_eq!(of("https://github.com/ana/shop.git\n"), "github.com ana/shop");
        assert_eq!(of("git@work:ana/shop"), "work ana/shop");
        assert_eq!(of("ssh://git@ssh.github.com:443/ana/shop.git"), "ssh.github.com ana/shop");
        assert_eq!(of("https://ana:x@github.com/ana/shop"), "github.com ana/shop");
        for bad in ["C:\\repos\\shop", "git@-oProxy:ana/shop", "https://github.com/ana", "../shop"] {
            assert_eq!(of(bad), "", "{bad}");
        }
    }

    #[test]
    fn checks_that_fail() {
        let run = |status: &str, end: &str| json!({"status": status, "conclusion": end, "workflowName": "App", "url": "https://github.com/a/b/actions/runs/1"});
        assert_eq!(read_checks(&json!([])), Checks::None);
        assert_eq!(read_checks(&json!([run("completed", "success"), run("in_progress", "")])), Checks::Going);
        assert_eq!(read_checks(&json!([run("completed", "success"), run("completed", "skipped")])), Checks::Good);
        assert_eq!(read_checks(&json!([run("in_progress", ""), run("completed", "failure")])), Checks::Bad("App".into(), "https://github.com/a/b/actions/runs/1".into()));
    }
}
