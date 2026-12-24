//! Tells when there is a newer version of Vértice: once a day it looks at the latest release of
//! its public repository on GitHub. It sends nothing about the user or the computer, it downloads
//! nothing, and it can be turned off in Settings.
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::engine::lock;
use crate::i18n::es;
use crate::setup::version;
use crate::util::{log, now_ms, str_at, write_atomic, Result};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const LATEST: &str = "https://api.github.com/repos/asanchezx96/vertice-myaa/releases/latest";
const RELEASES: &str = "https://github.com/asanchezx96/vertice-myaa/releases";
const DAY: i64 = 24 * 3_600_000;
/// Without connection it is tried again after this long.
const RETRY: i64 = 3_600_000;

/// A newer version than this one.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, specta::Type)]
pub struct Update {
    pub version: String,
    /// Its page: what is new and the download.
    pub url: String,
}

/// Kept in updates.json.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Seen {
    off: bool,
    /// When GitHub was last asked, and whether it answered.
    asked: i64,
    failed: bool,
    latest: Option<Update>,
    /// The last version told with a notification.
    told: String,
}

pub struct Updates {
    file: PathBuf,
    seen: Mutex<Seen>,
}

/// The version of a release, if it is one to offer: published, and with its page in the repository.
fn release(v: &Value) -> Option<Update> {
    let tag = str_at(v, &["tag_name"])?.strip_prefix('v')?;
    let numbers = tag.split('.').count() == 3 && tag.split('.').all(|n| !n.is_empty() && n.len() < 6 && n.bytes().all(|b| b.is_ascii_digit()));
    let url = str_at(v, &["html_url"])?;
    (numbers && v["draft"] != true && v["prerelease"] != true && url.starts_with(&format!("{RELEASES}/"))).then(|| Update { version: tag.into(), url: url.into() })
}

fn newer(u: &Update) -> bool {
    version(&u.version) > version(CURRENT)
}

impl Seen {
    fn due(&self, now: i64) -> bool {
        let wait = if self.failed { RETRY } else { DAY };
        // A clock set back must not stop it for ever.
        !self.off && !(0..wait).contains(&(now - self.asked))
    }

    /// The version to tell with a notification, only once.
    fn news(&mut self) -> Option<Update> {
        let u = self.latest.clone().filter(|u| !self.off && newer(u) && u.version != self.told)?;
        self.told.clone_from(&u.version);
        Some(u)
    }
}

impl Updates {
    pub fn load(data_dir: &Path) -> Self {
        let file = data_dir.join("updates.json");
        let seen = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Updates { file, seen: Mutex::new(seen) }
    }

    fn change<T>(&self, f: impl FnOnce(&mut Seen) -> T) -> T {
        let mut s = lock(&self.seen);
        let r = f(&mut s);
        let _ = write_atomic(&self.file, &serde_json::to_vec(&*s).unwrap_or_default());
        r
    }

    pub fn enabled(&self) -> bool {
        !lock(&self.seen).off
    }

    pub fn set_enabled(&self, on: bool) {
        self.change(|s| s.off = !on);
    }

    /// The newer version there is, if any.
    pub fn found(&self) -> Option<Update> {
        lock(&self.seen).latest.clone().filter(newer)
    }

    pub fn checked(&self) -> bool {
        let s = lock(&self.seen);
        s.asked > 0 && !s.failed
    }

    /// Asks GitHub now.
    pub fn look(&self) -> Result<()> {
        // GitHub refuses requests that do not say what program makes them.
        let r = crate::providers::http_json(LATEST, &[("User-Agent", "vertice"), ("Accept", "application/vnd.github+json")], None, Duration::from_secs(10));
        self.change(|s| {
            s.asked = now_ms();
            s.failed = r.is_err();
            if let Ok(v) = &r {
                s.latest = release(v);
            }
        });
        r.map(drop)
    }

    /// From the background thread: asks when it is time, and tells what is new.
    pub fn tick(&self, app: &AppHandle) {
        if !lock(&self.seen).due(now_ms()) {
            return;
        }
        if let Err(e) = self.look() {
            log(format!("Looking for a new version: {}", e.0));
            return;
        }
        if !lock(&self.seen).latest.as_ref().is_some_and(newer) {
            return;
        }
        if let Some(u) = self.change(Seen::news) {
            let (title, body) = if es() {
                (format!("Vértice {} está disponible", u.version), format!("Tienes la {CURRENT}. Pulsa para ver qué trae y descargarla."))
            } else {
                (format!("Vértice {} is available", u.version), format!("You have {CURRENT}. Click to see what is new and download it."))
            };
            crate::notify::show(app, &title, &body, &u.url);
        }
    }
}

/// What the state tells of this: whether it looks for new versions, the one it found and whether
/// the last look went well.
pub fn state(app: &AppHandle) -> (bool, Option<Update>, bool) {
    app.try_state::<Updates>().map_or((false, None, false), |u| (u.enabled(), u.found(), u.checked()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn page(tag: &str) -> Value {
        json!({ "tag_name": tag, "html_url": format!("{RELEASES}/tag/{tag}"), "draft": false, "prerelease": false })
    }

    #[test]
    fn only_a_published_version_of_this_repository() {
        assert_eq!(release(&page("v9.10.1")).unwrap().version, "9.10.1");
        for bad in ["9.10.1", "v9.10", "v9.10.1-beta", "v9..1", "vx.y.z"] {
            assert_eq!(release(&page(bad)), None, "{bad}");
        }
        let with = |k: &str, v: Value| {
            let mut p = page("v9.10.1");
            p[k] = v;
            release(&p)
        };
        assert_eq!(with("draft", json!(true)), None);
        assert_eq!(with("prerelease", json!(true)), None);
        assert_eq!(with("html_url", json!("https://example.com/v9.10.1")), None);
    }

    #[test]
    fn told_once_and_only_if_newer() {
        let of = |v: &str| Seen { latest: Some(Update { version: v.into(), url: String::new() }), ..Seen::default() };
        assert_eq!(of(CURRENT).news(), None);
        assert_eq!(of("0.9.0").news(), None);
        let mut s = of("99.0.0");
        assert_eq!(s.news().unwrap().version, "99.0.0");
        assert_eq!(s.news(), None);
        assert_eq!(Seen { off: true, ..of("99.0.0") }.news(), None);
    }

    #[test]
    fn asked_once_a_day() {
        let now = 1_800_000_000_000;
        let at = |asked: i64, failed: bool, off: bool| Seen { asked, failed, off, ..Seen::default() }.due(now);
        assert!(at(0, false, false));
        assert!(!at(now - 1000, false, false));
        assert!(!at(now - 2 * RETRY, false, false));
        assert!(at(now - 2 * RETRY, true, false), "sooner after a failure");
        assert!(at(now - DAY, false, false));
        assert!(at(now + DAY, false, false), "the clock was ahead");
        assert!(!at(0, false, true));
    }
}
