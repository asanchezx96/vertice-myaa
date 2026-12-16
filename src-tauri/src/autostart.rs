//! "Start with Windows": a value in HKCU\Software\Microsoft\Windows\CurrentVersion\Run.
const NAME: &str = "Vertice";
/// Value name used by the earlier versions (Electron and "AI Tokens").
const OLD_NAME: &str = "ai-tokens-dashboard";

fn command() -> String {
    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
    format!("\"{exe}\" --hidden")
}

#[cfg(windows)]
pub fn enabled() -> bool {
    crate::win::run_get(NAME).is_some_and(|v| v == command())
}

#[cfg(windows)]
pub fn set(on: bool) -> crate::util::Result<()> {
    crate::win::run_set(NAME, on.then(command).as_deref())
}

/// An earlier version left its own entry: replace it with this app's.
#[cfg(windows)]
pub fn migrate() {
    if crate::win::run_get(OLD_NAME).is_some() {
        let _ = crate::win::run_set(OLD_NAME, None);
        let _ = set(true);
    }
}

#[cfg(not(windows))]
pub fn enabled() -> bool {
    false
}
#[cfg(not(windows))]
pub fn set(_: bool) -> crate::util::Result<()> {
    Err("Solo disponible en Windows".into())
}
#[cfg(not(windows))]
pub fn migrate() {}
