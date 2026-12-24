//! Small helpers shared by every module.
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use serde_json::Value;

/// Error type for everything the UI can see: a plain message in the interface language
/// (see i18n.rs).
#[derive(Debug, specta::Type)]
pub struct AppError(pub String);

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for AppError {}
impl serde::Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}
impl From<io::Error> for AppError {
    fn from(e: io::Error) -> Self {
        AppError(e.to_string())
    }
}
impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        AppError(format!("{}: {e}", crate::i18n::tr("Invalid JSON", "JSON no válido")))
    }
}
impl From<tauri::Error> for AppError {
    fn from(e: tauri::Error) -> Self {
        AppError(e.to_string())
    }
}
impl From<&str> for AppError {
    fn from(s: &str) -> Self {
        AppError(s.to_string())
    }
}
impl From<String> for AppError {
    fn from(s: String) -> Self {
        AppError(s)
    }
}

pub type Result<T> = std::result::Result<T, AppError>;

/// `return Err(...)` with a formatted message.
#[macro_export]
macro_rules! bail {
    ($($t:tt)*) => { return Err($crate::util::AppError(format!($($t)*))) };
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Writes through a temp file and a rename, so readers never see half a file.
pub fn write_atomic(file: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension(format!("tmp-{}-{}", std::process::id(), now_ms()));
    fs::write(&tmp, data)?;
    fs::rename(&tmp, file).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

pub fn read_json(file: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

/// Local calendar day ("YYYY-MM-DD") of a timestamp in milliseconds.
pub fn day_of_ms(ms: i64) -> Option<String> {
    use chrono::{Local, TimeZone};
    Local.timestamp_millis_opt(ms).single().map(|d| d.format("%Y-%m-%d").to_string())
}

/// Local "YYYY-MM-DD HH" of a timestamp in milliseconds (for the hour-of-day map).
pub fn hour_of_ms(ms: i64) -> Option<String> {
    use chrono::{Local, TimeZone};
    Local.timestamp_millis_opt(ms).single().map(|d| d.format("%Y-%m-%d %H").to_string())
}

/// Data files were renamed to English in 2.1: moves the old ones (if any) to their new names,
/// and removes the old copy of the launcher script (it is written again as open.ps1).
pub fn migrate_data_files(dir: &Path) {
    for (old, new) in [
        ("avisos.json", "alerts.json"),
        ("topes.json", "limit-hits.json"),
        ("recientes.json", "recent.json"),
        ("respaldo.json", "backup.json"),
        ("folders.json.antes", "folders.json.bak"),
    ] {
        let (o, n) = (dir.join(old), dir.join(new));
        if o.exists() && !n.exists() {
            match fs::rename(&o, &n) {
                Ok(()) => log(format!("Renamed {old} to {new}")),
                Err(e) => log(format!("Could not rename {old} to {new}: {e}")),
            }
        }
    }
    let _ = fs::remove_file(dir.join("abrir.ps1"));
}

// ---------------- log ----------------

static LOG_FILE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
const LOG_MAX: u64 = 1024 * 1024;

/// vertice.log in the app's data folder (set once at startup).
pub fn log_init(dir: &Path) {
    let _ = LOG_FILE.set(dir.join("vertice.log"));
}

/// Appends a dated line to vertice.log; past 1 MB the old log becomes vertice.log.1.
pub fn log(msg: impl AsRef<str>) {
    use std::io::Write;
    let Some(f) = LOG_FILE.get() else { return };
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if fs::metadata(f).is_ok_and(|m| m.len() > LOG_MAX) {
        let _ = fs::rename(f, f.with_extension("log.1"));
    }
    let when = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    if let Ok(mut fh) = fs::OpenOptions::new().create(true).append(true).open(f) {
        let _ = writeln!(fh, "{when}  {}", msg.as_ref().replace('\n', " "));
    }
}

/// The last `n` lines of the log (newest last).
pub fn log_tail(n: usize) -> String {
    let Some(f) = LOG_FILE.get() else { return String::new() };
    let text = fs::read_to_string(f).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// Local calendar day of an RFC 3339 / ISO 8601 timestamp.
pub fn day_of_iso(s: &str) -> Option<String> {
    chrono::DateTime::parse_from_rfc3339(s).ok().and_then(|d| day_of_ms(d.timestamp_millis()))
}

pub fn iso_to_ms(s: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(s).ok().map(|d| d.timestamp_millis())
}

/// Payload of a JWT, without checking the signature (only used to read claims we already hold).
pub fn decode_jwt(token: &str) -> Option<Value> {
    let payload = token.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Every file under `dir` (recursively) whose name passes `keep`.
pub fn list_files(dir: &Path, keep: &dyn Fn(&str) -> bool, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        let p = e.path();
        if ft.is_dir() {
            list_files(&p, keep, out);
        } else if keep(&e.file_name().to_string_lossy()) {
            out.push(p);
        }
    }
}

pub fn mtime_ms(p: &Path) -> Option<i64> {
    let m = fs::metadata(p).ok()?.modified().ok()?;
    Some(m.duration_since(UNIX_EPOCH).ok()?.as_millis() as i64)
}

/// `v[a][b]...` as &str.
pub fn str_at<'a>(v: &'a Value, path: &[&str]) -> Option<&'a str> {
    let mut cur = v;
    for k in path {
        cur = cur.get(*k)?;
    }
    cur.as_str()
}

/// Runs a program with no window and returns whether it ended well and what it said; None if it
/// could not start or did not end in time.
pub fn output(cmd: &mut std::process::Command, time: std::time::Duration) -> Option<(bool, String)> {
    use std::io::Read;
    use std::process::Stdio;
    let mut child = crate::cli::hidden(cmd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut out = child.stdout.take()?;
    let reading = std::thread::spawn(move || {
        let mut s = Vec::new();
        out.read_to_end(&mut s).map(|_| s)
    });
    let begun = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let s = reading.join().ok()?.ok()?;
                return Some((status.success(), String::from_utf8_lossy(&s).into_owned()));
            }
            Ok(None) if begun.elapsed() < time => std::thread::sleep(std::time::Duration::from_millis(30)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}
