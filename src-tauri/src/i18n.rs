//! Interface language (English or Spanish) for everything the Rust side shows: the tray
//! menu, notifications, dialogs, diagnostics and error messages. The pages translate
//! themselves (ui/src/lib/i18n.ts) and follow the same setting, kept in settings.json.
//!
//! Strings stay next to the code that uses them: `tr("English", "Español")`, or
//! `if es() { format!(…) } else { format!(…) }` when there are arguments.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use serde_json::json;

use crate::util::{read_json, write_atomic};

static SPANISH: AtomicBool = AtomicBool::new(false);
static FILE: OnceLock<PathBuf> = OnceLock::new();

pub fn es() -> bool {
    SPANISH.load(Ordering::Relaxed)
}

/// The English or the Spanish text, by the current language.
pub fn tr(en: &'static str, es_text: &'static str) -> &'static str {
    if es() {
        es_text
    } else {
        en
    }
}

/// "en" or "es".
pub fn lang() -> &'static str {
    if es() {
        "es"
    } else {
        "en"
    }
}

/// Reads settings.json; with no choice saved yet, follows the Windows display language.
pub fn init(data_dir: &Path) {
    let file = data_dir.join("settings.json");
    SPANISH.store(saved(&file).map_or_else(system_is_spanish, |l| l == "es"), Ordering::Relaxed);
    let _ = FILE.set(file);
}

/// Saves the choice ("en" or "es"; anything else means English).
pub fn set(lang: &str) {
    SPANISH.store(lang == "es", Ordering::Relaxed);
    if let Some(f) = FILE.get() {
        save(f, self::lang());
    }
}

fn saved(file: &Path) -> Option<String> {
    read_json(file).and_then(|v| v["lang"].as_str().map(str::to_owned))
}

/// Writes `lang` into settings.json, keeping the other settings in it.
fn save(file: &Path, lang: &str) {
    let mut v = read_json(file).filter(|v| v.is_object()).unwrap_or_else(|| json!({}));
    v["lang"] = json!(lang);
    let _ = write_atomic(file, v.to_string().as_bytes());
}

#[cfg(windows)]
fn system_is_spanish() -> bool {
    // Primary language id of the user's display language; LANG_SPANISH = 0x0A.
    let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    id & 0x3ff == 0x0a
}

#[cfg(not(windows))]
fn system_is_spanish() -> bool {
    std::env::var("LANG").is_ok_and(|l| l.starts_with("es"))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Tests never change the global language: the others check English texts.
    #[test]
    fn choice_is_saved_and_read_back() {
        let dir = std::env::temp_dir().join(format!("vertice-i18n-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("settings.json");
        assert_eq!(saved(&f), None);
        std::fs::write(&f, r#"{"lang":"es","other":1}"#).unwrap();
        assert_eq!(saved(&f).as_deref(), Some("es"));
        save(&f, "en");
        let v = read_json(&f).unwrap();
        assert_eq!(v["lang"], "en");
        assert_eq!(v["other"], 1, "other settings are kept");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn english_by_default() {
        assert_eq!(tr("Yes", "Sí"), "Yes");
        assert_eq!(lang(), "en");
    }
}
