//! Backup of the configuration (accounts, folders and notification switches) to a folder
//! that a cloud app keeps in sync: OneDrive, Google Drive for desktop, Dropbox, iCloud, or
//! any folder the user chooses. The cloud app uploads it; Vértice itself still talks to no
//! server and keeps no login (no API key or OAuth: those services need a sign-in, and their
//! desktop apps already do it).
//!
//! What is saved: folders.json (account names and which tools have their own sign-in,
//! folders and their account) and the notification switches. Never the sessions: after a
//! restore, each account signs in again inside Claude Code / Codex.
//! File: <folder>\Vertice\vertice-<equipo>.json (one per computer).
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::engine::lock;
use crate::i18n::tr;
use crate::util::{log, now_ms, read_json, write_atomic, AppError, Result};

const SUBDIR: &str = "Vertice";

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct BackupCfg {
    /// Folder chosen for the backups (inside it, a Vertice subfolder is used).
    pub dir: Option<PathBuf>,
    /// Save a copy by itself whenever the configuration changes.
    pub auto: bool,
    pub last: Option<i64>,
    /// Fingerprint of what was last saved (to save only when something changed).
    last_sig: String,
}

pub struct Backup {
    file: PathBuf,
    data_dir: PathBuf,
    cfg: Mutex<BackupCfg>,
}

/// What Settings shows about the backup.
#[derive(Serialize, specta::Type)]
pub struct BackupView {
    pub dir: Option<PathBuf>,
    pub auto: bool,
    pub last: Option<i64>,
    /// Cloud folders found on this computer.
    pub places: Vec<Place>,
    /// Copies in the chosen folder (from any computer).
    pub saved: Vec<Saved>,
}

#[derive(Serialize, specta::Type)]
pub struct Place {
    pub name: String,
    pub path: String,
}

#[derive(Serialize, specta::Type)]
pub struct Saved {
    pub path: String,
    pub machine: String,
    pub created: i64,
}

fn machine() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "equipo".into())
}

/// Cloud folders found on this computer.
pub fn places() -> Vec<Place> {
    let mut out: Vec<Place> = Vec::new();
    let mut push = |name: &str, p: PathBuf| {
        if p.is_dir() && !out.iter().any(|x| x.path.eq_ignore_ascii_case(&p.display().to_string())) {
            out.push(Place { name: name.into(), path: p.display().to_string() });
        }
    };
    for (var, name) in [("OneDriveConsumer", "OneDrive"), ("OneDriveCommercial", "OneDrive (trabajo)"), ("OneDrive", "OneDrive")] {
        if let Some(p) = std::env::var_os(var) {
            push(name, PathBuf::from(p));
        }
    }
    // Google Drive for desktop: a drive letter (G: by default) with "Mi unidad".
    for l in b'D'..=b'Z' {
        for sub in ["Mi unidad", "My Drive"] {
            push("Google Drive", PathBuf::from(format!("{}:\\{sub}", l as char)));
        }
    }
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default();
    push("Google Drive", home.join("Google Drive"));
    for base in ["LOCALAPPDATA", "APPDATA"] {
        let info = std::env::var_os(base).map(PathBuf::from).unwrap_or_default().join("Dropbox").join("info.json");
        if let Some(j) = read_json(&info) {
            for k in ["personal", "business"] {
                if let Some(p) = j.pointer(&format!("/{k}/path")).and_then(Value::as_str) {
                    push(if k == "personal" { "Dropbox" } else { "Dropbox (trabajo)" }, PathBuf::from(p));
                }
            }
        }
    }
    push("iCloud Drive", home.join("iCloudDrive"));
    out
}

impl Backup {
    pub fn load(data_dir: &Path) -> Self {
        let file = data_dir.join("backup.json");
        let cfg = read_json(&file).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
        Backup { file, data_dir: data_dir.to_path_buf(), cfg: Mutex::new(cfg) }
    }

    fn save_cfg(&self, c: &BackupCfg) {
        if let Ok(b) = serde_json::to_vec_pretty(c) {
            let _ = write_atomic(&self.file, &b);
        }
    }

    /// What is backed up, as one JSON document.
    fn snapshot(&self) -> Value {
        let alerts = read_json(&self.data_dir.join("alerts.json")).unwrap_or(Value::Null);
        json!({
            "app": "Vértice",
            "version": 1,
            "created": now_ms(),
            "machine": machine(),
            "folders": read_json(&self.data_dir.join("folders.json")).unwrap_or(Value::Null),
            "alerts": { "off": alerts["off"], "weekly_off": alerts["weekly_off"], "agents_off": alerts["agents_off"], "projects_off": alerts["projects_off"] },
        })
    }

    fn sig(snap: &Value) -> String {
        let mut s = snap.clone();
        s["created"] = Value::Null;
        sha1_smol::Sha1::from(s.to_string()).digest().to_string()
    }

    pub fn view(&self) -> BackupView {
        let c = lock(&self.cfg).clone();
        BackupView { saved: c.dir.as_deref().map(list).unwrap_or_default(), dir: c.dir, auto: c.auto, last: c.last, places: places() }
    }

    pub fn set(&self, dir: Option<PathBuf>, auto: bool) -> Result<()> {
        if let Some(d) = &dir {
            if !d.is_dir() {
                crate::bail!("{}: {}", tr("That folder does not exist", "Esa carpeta no existe"), d.display());
            }
        }
        let mut c = lock(&self.cfg);
        if c.dir != dir {
            c.last_sig.clear(); // new place: the next automatic pass saves a copy there
        }
        c.dir = dir;
        c.auto = auto;
        self.save_cfg(&c);
        Ok(())
    }

    /// Saves a copy now. Returns where.
    pub fn save_now(&self) -> Result<PathBuf> {
        let mut c = lock(&self.cfg);
        let dir = c.dir.clone().ok_or(tr("First choose where to save the backup", "Elige primero dónde guardar la copia"))?;
        let snap = self.snapshot();
        let file = dir.join(SUBDIR).join(format!("vertice-{}.json", machine()));
        write_atomic(&file, &serde_json::to_vec_pretty(&snap)?)
            .map_err(|e| AppError(format!("{} {}: {e}", tr("Could not save the backup in", "No se pudo guardar la copia en"), file.display())))?;
        c.last = Some(now_ms());
        c.last_sig = Self::sig(&snap);
        self.save_cfg(&c);
        log(format!("Settings backup saved to {}", file.display()));
        Ok(file)
    }

    /// Automatic copy: only when it is on and something changed since the last one.
    pub fn tick(&self) {
        let (auto, dir, last) = {
            let c = lock(&self.cfg);
            (c.auto, c.dir.clone(), c.last_sig.clone())
        };
        if !auto || dir.is_none() || Self::sig(&self.snapshot()) == last {
            return;
        }
        if let Err(e) = self.save_now() {
            log(format!("Automatic backup: {e}"));
        }
    }

    /// Puts a saved copy's configuration in place (the current one is kept as
    /// folders.json.bak). The caller reloads the folder list.
    pub fn restore(&self, file: &Path) -> Result<Value> {
        let v = read_json(file).ok_or(tr("That file could not be read as a Vértice backup", "Ese archivo no se pudo leer como copia de Vértice"))?;
        if v["app"] != "Vértice" || !v["folders"].is_object() {
            crate::bail!("{}", tr("That file is not a Vértice backup", "Ese archivo no es una copia de Vértice"));
        }
        let target = self.data_dir.join("folders.json");
        if target.exists() {
            std::fs::copy(&target, self.data_dir.join("folders.json.bak"))?;
        }
        write_atomic(&target, &serde_json::to_vec_pretty(&v["folders"])?)?;
        log(format!("Settings restored from {} (backup of {})", file.display(), v["machine"].as_str().unwrap_or("?")));
        // Backups made before 2.1 call the alert switches "avisos".
        Ok(if v["alerts"].is_object() { v["alerts"].clone() } else { v["avisos"].clone() })
    }
}

/// Copies saved in `dir`\Vertice, newest first.
pub fn list(dir: &Path) -> Vec<Saved> {
    let mut out: Vec<Saved> = std::fs::read_dir(dir.join(SUBDIR))
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "json"))
                .filter_map(|p| {
                    let v = read_json(&p)?;
                    (v["app"] == "Vértice").then(|| Saved {
                        path: p.display().to_string(),
                        machine: v["machine"].as_str().unwrap_or("?").into(),
                        created: v["created"].as_i64().unwrap_or(0),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|s| std::cmp::Reverse(s.created));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_list_and_restore() {
        let base = std::env::temp_dir().join(format!("vertice-backup-{}", std::process::id()));
        let (data, cloud) = (base.join("data"), base.join("nube"));
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(&cloud).unwrap();
        std::fs::write(data.join("folders.json"), r#"{"entries":[{"path":"C:\\x","profile":""}],"profiles":[]}"#).unwrap();
        let b = Backup::load(&data);
        assert!(b.save_now().is_err(), "no folder chosen yet");
        b.set(Some(cloud.clone()), true).unwrap();
        b.tick();
        let saved = list(&cloud);
        assert_eq!(saved.len(), 1);
        let first = lock(&b.cfg).last;
        b.tick(); // nothing changed: no new copy
        assert_eq!(lock(&b.cfg).last, first);

        std::fs::write(data.join("folders.json"), "{}").unwrap();
        b.restore(Path::new(&saved[0].path)).unwrap();
        assert!(std::fs::read_to_string(data.join("folders.json")).unwrap().contains("C:\\\\x"));
        assert_eq!(std::fs::read_to_string(data.join("folders.json.bak")).unwrap(), "{}");
        assert!(b.restore(&data.join("folders.json")).is_err(), "not a backup");
        let _ = std::fs::remove_dir_all(base);
    }
}
