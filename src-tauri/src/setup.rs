//! Vértice installs itself. Started from anywhere but %LOCALAPPDATA%\Programs\Vertice (a
//! download, a copy someone passed along), vertice.exe writes the scripts embedded at build
//! time (setup.ps1, uninstall.ps1 and the VS Code extension in vscode/) to %TEMP%\vertice-setup
//! and runs setup.ps1, which closes the running copy, copies this exe there, adds the shortcuts
//! and the Installed apps entry, starts the installed copy with the same arguments and installs
//! the extension. This copy then leaves. Nothing is asked: it is the same per-user install as
//! install.ps1, with no administrator rights.
//!
//! If that same build (or a newer one) is already installed, the copy only hands over to it.
//! Debug builds never install themselves, and `--no-install` runs a copy where it is.
//! The System check shows whether the extension is installed and current, and installs it
//! again with this build's copy (see diag.rs).
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::util::{read_json, AppError, Result};

/// Runs this copy where it is, without installing it.
pub const NO_INSTALL: &str = "--no-install";
pub const EXTENSION_ID: &str = "faro.vertice";
const EXTENSION_PACKAGE: &str = include_str!("../../vscode/package.json");
/// Written side by side as they are in the repository: the scripts find each other by path.
const FILES: [(&str, &str); 7] = [
    ("setup.ps1", include_str!("../../setup.ps1")),
    ("uninstall.ps1", include_str!("../../uninstall.ps1")),
    ("vscode/install-extension.ps1", include_str!("../../vscode/install-extension.ps1")),
    ("vscode/package.json", EXTENSION_PACKAGE),
    ("vscode/package.nls.json", include_str!("../../vscode/package.nls.json")),
    ("vscode/package.nls.es.json", include_str!("../../vscode/package.nls.es.json")),
    ("vscode/extension.js", include_str!("../../vscode/extension.js")),
];
#[cfg(windows)]
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Vertice";

/// Where the app is installed; the VS Code extension looks for it there too.
pub fn installed_exe() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(r"Programs\Vertice\vertice.exe")
}

/// Whether this process is the installed copy.
pub fn is_installed() -> bool {
    std::env::current_exe().is_ok_and(|me| same_path(&me, &installed_exe()))
}

/// Both paths name the same existing file (short names, case and `..` resolved).
fn same_path(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase(),
        _ => false,
    }
}

fn same_content(a: &Path, b: &Path) -> bool {
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(x), Ok(y)) if x.len() == y.len() => matches!((std::fs::read(a), std::fs::read(b)), (Ok(x), Ok(y)) if x == y),
        _ => false,
    }
}

/// "2.10.0" → [2, 10, 0], so versions compare as numbers.
pub fn version(v: &str) -> [u32; 3] {
    let mut out = [0; 3];
    for (slot, part) in out.iter_mut().zip(v.trim().split('.')) {
        *slot = part.parse().unwrap_or(0);
    }
    out
}

/// The installed copy is a later version than this one (from its Installed apps entry).
#[cfg(windows)]
fn installed_is_newer() -> bool {
    crate::win::reg_get(UNINSTALL_KEY, "DisplayVersion").is_some_and(|v| version(&v) > version(env!("CARGO_PKG_VERSION")))
}
#[cfg(not(windows))]
fn installed_is_newer() -> bool {
    false
}

/// Installs this copy if it is not the installed one (see the module doc). True when the
/// installed copy was started, or is being installed, with these arguments: this process must
/// leave then. False: carry on here (installed copy, debug build, `--no-install`, or the setup
/// could not even start).
pub fn self_install(args: &[String]) -> bool {
    if cfg!(debug_assertions) || !cfg!(windows) || args.iter().any(|a| a == NO_INSTALL) {
        return false;
    }
    let Ok(me) = std::env::current_exe() else { return false };
    let target = installed_exe();
    if same_path(&me, &target) {
        return false;
    }
    let rest = args.get(1..).unwrap_or_default();
    if target.is_file() && (same_content(&me, &target) || installed_is_newer()) {
        return Command::new(&target).args(rest).spawn().is_ok();
    }
    let run = || -> Result<()> {
        let dir = write_files()?;
        powershell(&dir.join("setup.ps1")).arg("-Source").arg(&me).arg("-FromApp").env("VERTICE_SETUP_ARGS", command_line(rest)).spawn()?;
        Ok(())
    };
    run().is_ok()
}

/// Writes the embedded files to %TEMP%\vertice-setup and returns that folder.
fn write_files() -> Result<PathBuf> {
    let dir = std::env::temp_dir().join("vertice-setup");
    for (name, text) in FILES {
        let file = dir.join(name);
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&file, text)?;
    }
    Ok(dir)
}

fn powershell(script: &Path) -> Command {
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(script);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

/// The arguments as one Windows command line, quoted the way programs split it back
/// (setup.ps1 hands it to Start-Process as it is).
fn command_line(args: &[String]) -> String {
    args.iter().map(|a| quote(a)).collect::<Vec<_>>().join(" ")
}

fn quote(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_string();
    }
    let mut out = String::from('"');
    let mut slashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                // Backslashes before a quote are escaped, and so is the quote.
                out.extend(std::iter::repeat_n('\\', slashes * 2 + 1));
                out.push('"');
                slashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', slashes));
                out.push(c);
                slashes = 0;
            }
        }
    }
    // Backslashes before the closing quote too ("C:\" → "C:\\").
    out.extend(std::iter::repeat_n('\\', slashes * 2));
    out.push('"');
    out
}

// ---------------- the VS Code extension ----------------

/// Version of the extension this build carries.
pub fn extension_version() -> String {
    serde_json::from_str::<serde_json::Value>(EXTENSION_PACKAGE.trim_start_matches('\u{feff}')).ok().and_then(|v| v["version"].as_str().map(str::to_owned)).unwrap_or_default()
}

/// One list of installed extensions: VS Code's default profile (`profile` = None) or one of
/// the user's profiles, with the version of the Vértice extension in it, if any.
pub struct ExtensionList {
    pub profile: Option<String>,
    pub version: Option<String>,
}

/// The Vértice extension in the default profile and in each profile with its own extensions.
pub fn extension_lists() -> Vec<ExtensionList> {
    let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default());
    let user = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join(r"Code\User");
    let mut out = vec![ExtensionList { profile: None, version: version_in(&home.join(r".vscode\extensions\extensions.json")) }];
    let profiles = read_json(&user.join(r"globalStorage\storage.json")).and_then(|v| v["userDataProfiles"].as_array().cloned()).unwrap_or_default();
    for p in profiles {
        let (Some(location), Some(name)) = (p["location"].as_str(), p["name"].as_str()) else { continue };
        // Built-in profiles, and those sharing the default extensions, have no list of their own.
        if location.starts_with("builtin") || p["useDefaultFlags"]["extensions"].as_bool() == Some(true) {
            continue;
        }
        out.push(ExtensionList { profile: Some(name.to_string()), version: version_in(&user.join("profiles").join(location).join("extensions.json")) });
    }
    out
}

fn version_in(list: &Path) -> Option<String> {
    let v = read_json(list)?;
    v.as_array()?
        .iter()
        .find(|e| e["identifier"]["id"].as_str().is_some_and(|id| id.eq_ignore_ascii_case(EXTENSION_ID)))
        .map(|e| e["version"].as_str().unwrap_or_default().to_string())
}

/// Installs this build's extension in VS Code, in every profile, and waits for it.
pub fn install_extension() -> Result<()> {
    let dir = write_files()?;
    let out = powershell(&dir.join(r"vscode\install-extension.ps1")).output()?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let last = err.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or_default();
    Err(AppError(format!("{}: {last}", crate::i18n::tr("The extension could not be installed", "No se pudo instalar la extensión"))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_like_windows_splits() {
        assert_eq!(command_line(&[]), "");
        assert_eq!(command_line(&["--widget".into()]), "--widget");
        assert_eq!(command_line(&["--open".into(), r"C:\proyectos\mi proyecto".into()]), r#"--open "C:\proyectos\mi proyecto""#);
        // No spaces: bare, and a trailing backslash with no quote after it is literal.
        assert_eq!(quote(r"C:\"), r"C:\");
        assert_eq!(quote(r"C:\a b\"), r#""C:\a b\\""#);
        assert_eq!(quote(r#"say "hi""#), r#""say \"hi\"""#);
        assert_eq!(quote(""), r#""""#);
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert!(version("2.10.0") > version("2.9.9"));
        assert_eq!(version("2.2"), version("2.2.0"));
        assert!(version("3.0.0") > version("2.2.0"));
    }

    #[test]
    fn carries_the_extension_and_its_version() {
        assert!(!extension_version().is_empty());
        assert!(FILES.iter().all(|(_, text)| !text.is_empty()));
    }
}
