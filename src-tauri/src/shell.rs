//! Ways to open a project with its accounts without opening the panel. Both run
//! `vertice.exe --open <path>`:
//!  - Explorer context menu on folders, inside folders and on .code-workspace files
//!    (HKCU\Software\Classes; in Windows 11 under "Show more options", or Shift + right
//!    click), and "Open with" on .code-workspace files, which Windows 11 shows in its short
//!    menu (a top-level item there needs a packaged app, which this is not);
//!  - one Start-menu shortcut per added folder, in "VS Code (Vértice)", so typing the
//!    project's name in Start opens it.
//!
//! Labels follow the interface language; they are written again at every start and when
//! the language changes.
use std::path::PathBuf;
use std::process::Command;

use crate::i18n::tr;
use crate::util::Result;

const VERB: &str = "VerticeVSCode";
/// "Open with" entry for .code-workspace files.
const PROGID_NAME: &str = "Vertice.VSCodeAccount";
const PROGID: &str = "Software\\Classes\\Vertice.VSCodeAccount";
/// Names used before 2.1 (when the app was still called AI Tokens), removed on the way.
const OLD_VERB: &str = "AiTokensVSCode";
const OLD_PROGID_NAME: &str = "AiTokens.VSCodeCuenta";
const APP: &str = "Software\\Classes\\Applications\\vertice.exe";
/// Same entry under the name the app had before (AI Tokens).
const OLD_APP: &str = "Software\\Classes\\Applications\\ai-tokens.exe";
const OPEN_WITH: &str = "Software\\Classes\\.code-workspace\\OpenWithProgids";
/// (registry key under HKCU\Software\Classes, placeholder Explorer fills in)
const MENUS: [(&str, &str); 3] = [("Directory\\shell", "%1"), ("Directory\\Background\\shell", "%V"), ("SystemFileAssociations\\.code-workspace\\shell", "%1")];

fn label() -> &'static str {
    tr("Open in VS Code with its account", "Abrir en VS Code con su cuenta")
}

fn app_name() -> &'static str {
    tr("VS Code with its account", "VS Code con su cuenta")
}

fn exe() -> String {
    std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default()
}

/// VS Code's own icon for the menu item and the shortcuts, when it is installed per user.
fn code_icon() -> String {
    let p = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default().join("Programs\\Microsoft VS Code\\Code.exe");
    if p.exists() {
        p.display().to_string()
    } else {
        exe()
    }
}

fn key(base: &str) -> String {
    format!("Software\\Classes\\{base}\\{VERB}")
}

fn old_key(base: &str) -> String {
    format!("Software\\Classes\\{base}\\{OLD_VERB}")
}

fn command(arg: &str) -> String {
    format!("\"{}\" --open \"{arg}\"", exe())
}

#[cfg(windows)]
pub fn explorer_enabled() -> bool {
    MENUS.iter().all(|(base, arg)| crate::win::reg_get(&format!("{}\\command", key(base)), "").as_deref() == Some(&command(arg)))
        && crate::win::reg_get(&format!("{PROGID}\\shell\\open\\command"), "").as_deref() == Some(&command("%1"))
}

/// Some earlier version of the menu is there (it may lack newer entries or point at an
/// old .exe): refresh it at startup.
#[cfg(windows)]
pub fn explorer_present() -> bool {
    [key(MENUS[0].0), old_key(MENUS[0].0)].iter().any(|k| crate::win::reg_get(&format!("{k}\\command"), "").is_some())
}

#[cfg(windows)]
pub fn set_explorer(on: bool) -> Result<()> {
    for (base, arg) in MENUS {
        let k = key(base);
        crate::win::reg_delete(&k);
        crate::win::reg_delete(&old_key(base));
        if on {
            crate::win::reg_set(&k, &[("MUIVerb", label()), ("Icon", &code_icon())])?;
            crate::win::reg_set(&format!("{k}\\command"), &[("", &command(arg))])?;
        }
    }
    crate::win::reg_delete(PROGID);
    crate::win::reg_delete(&format!("Software\\Classes\\{OLD_PROGID_NAME}"));
    crate::win::reg_delete(APP);
    crate::win::reg_delete(OLD_APP);
    crate::win::reg_delete_value(OPEN_WITH, PROGID_NAME);
    crate::win::reg_delete_value(OPEN_WITH, OLD_PROGID_NAME);
    if on {
        let icon = format!("{},0", code_icon());
        let kind = tr("VS Code workspace", "Workspace de VS Code");
        crate::win::reg_set(PROGID, &[("", kind), ("FriendlyTypeName", kind)])?;
        crate::win::reg_set(&format!("{PROGID}\\DefaultIcon"), &[("", &icon)])?;
        crate::win::reg_set(&format!("{PROGID}\\shell\\open"), &[("FriendlyAppName", app_name())])?;
        crate::win::reg_set(&format!("{PROGID}\\shell\\open\\command"), &[("", &command("%1"))])?;
        // Name shown in "Open with" (otherwise the .exe's own description).
        crate::win::reg_set(APP, &[("FriendlyAppName", app_name())])?;
        crate::win::reg_set(&format!("{APP}\\SupportedTypes"), &[(".code-workspace", "")])?;
        crate::win::reg_set(&format!("{APP}\\shell\\open\\command"), &[("", &command("%1"))])?;
        crate::win::reg_set(OPEN_WITH, &[(PROGID_NAME, "")])?;
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn explorer_enabled() -> bool {
    false
}
#[cfg(not(windows))]
pub fn explorer_present() -> bool {
    false
}
#[cfg(not(windows))]
pub fn set_explorer(_: bool) -> Result<()> {
    Err(tr("Only available on Windows", "Solo disponible en Windows").into())
}

pub struct Shortcut {
    pub name: String,
    pub path: String,
    pub description: String,
}

fn programs_dir() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default().join("Microsoft\\Windows\\Start Menu\\Programs")
}

/// Same name in every language, so changing the language never leaves a second folder.
fn start_menu_dir() -> PathBuf {
    programs_dir().join("VS Code (Vértice)")
}

/// Makes the Start-menu folder hold exactly `items` (an empty list removes the folder).
/// The folder is ours alone, so it is rebuilt from scratch every time. Runs in the background.
pub fn sync_start_menu(items: &[Shortcut]) {
    let dir = start_menu_dir();
    let list: Vec<serde_json::Value> = items
        .iter()
        .map(|s| {
            let safe: String = s.name.chars().map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
            serde_json::json!({ "file": dir.join(format!("{safe}.lnk")), "args": format!("--open \"{}\"", s.path), "desc": s.description, "dir": s.path })
        })
        .collect();
    // The folder had a Spanish name before 2.1.
    let _ = std::fs::remove_dir_all(programs_dir().join("VS Code con cuenta"));
    let data = serde_json::json!({ "dir": dir, "exe": exe(), "icon": code_icon(), "items": list }).to_string();
    // Data goes through an environment variable, never into the script text.
    const SCRIPT: &str = r#"
$d = $env:FARO_SHORTCUTS | ConvertFrom-Json
if (Test-Path -LiteralPath $d.dir) { Remove-Item -LiteralPath $d.dir -Recurse -Force }
if ($d.items.Count -eq 0) { return }
New-Item -ItemType Directory -Force -Path $d.dir | Out-Null
$sh = New-Object -ComObject WScript.Shell
foreach ($i in $d.items) {
  $l = $sh.CreateShortcut($i.file)
  $l.TargetPath = $d.exe; $l.Arguments = $i.args; $l.Description = $i.desc
  $l.IconLocation = $d.icon + ',0'
  if (Test-Path -LiteralPath $i.dir -PathType Container) { $l.WorkingDirectory = $i.dir }
  $l.Save()
}
"#;
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", SCRIPT]).env("FARO_SHORTCUTS", data);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    if let Err(e) = cmd.spawn() {
        crate::util::log(format!("Could not create the Start menu shortcuts: {e}"));
    }
}
