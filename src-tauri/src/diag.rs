//! "Check now" in Settings: checks that what Vértice depends on is in place and says how to fix
//! what is not. Only looks at local files, the PATH and the app's own registry values.
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Manager};

use crate::engine::{lock, Core, STALE_DAYS};
use crate::i18n::{es, tr};
use crate::paths;

/// Hotkeys that could not be registered at start (another program owns them).
pub static HOTKEY_ERRORS: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// The price table is worth checking again after this long.
const PRICES_STALE_DAYS: i64 = 60;

#[derive(serde::Serialize, specta::Type, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Ok,
    /// Not a problem, but worth knowing (an optional tool missing…).
    Info,
    Warn,
    Error,
}

/// One line of the check: what was looked at, what was found and how to fix it.
#[derive(serde::Serialize, specta::Type)]
pub struct DiagItem {
    pub level: Level,
    pub name: String,
    pub detail: String,
    pub fix: String,
    /// A fix the page offers as a button: "extension-install", "extension-update", or "" for none.
    pub action: String,
}

fn item(level: Level, name: &str, detail: impl Into<String>, fix: &str) -> DiagItem {
    DiagItem { level, name: name.into(), detail: detail.into(), fix: fix.into(), action: String::new() }
}

/// First file called `name` in a folder of the PATH.
fn in_path(names: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).flat_map(|d| names.iter().map(move |n| d.join(n))).find(|p| p.is_file())
}

/// Newest VS Code extension whose folder starts with `prefix` (e.g. "anthropic.claude-code-").
fn extension(prefix: &str) -> Option<String> {
    let home = paths::get().claude_dir.parent()?.to_path_buf();
    let dir = home.join(".vscode").join("extensions");
    let mut found: Vec<String> =
        std::fs::read_dir(dir).ok()?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.to_lowercase().starts_with(prefix)).collect();
    found.sort();
    found.pop().map(|n| n[prefix.len()..].to_string())
}

/// The Vértice extension: installed in every profile, and the version this build carries.
fn extension_item() -> DiagItem {
    let name = tr("Vértice extension in VS Code", "Extensión de Vértice en VS Code");
    let why = tr(
        "Without it, a project opened from File › Open Recent uses the account of the window it was opened from.",
        "Sin ella, un proyecto abierto desde Archivo › Abrir reciente usa la cuenta de la ventana desde la que se abrió.",
    );
    let bundled = crate::setup::extension_version();
    let lists = crate::setup::extension_lists();
    let profile = |l: &crate::setup::ExtensionList| l.profile.clone().unwrap_or_else(|| tr("default profile", "perfil predeterminado").to_string());
    let missing: Vec<String> = lists.iter().filter(|l| l.version.is_none()).map(profile).collect();
    let old = lists.iter().find_map(|l| l.version.clone().filter(|v| *v != bundled));
    let (mut it, action) = if missing.len() == lists.len() {
        (item(Level::Warn, name, tr("Not installed", "No está instalada"), why), "extension-install")
    } else if !missing.is_empty() {
        (item(Level::Warn, name, format!("{} {}", tr("Missing in:", "Falta en:"), missing.join(", ")), why), "extension-install")
    } else if let Some(v) = old {
        let detail = if es() { format!("Versión {v}; este Vértice trae la {bundled}") } else { format!("Version {v}; this Vértice brings {bundled}") };
        (item(Level::Warn, name, detail, tr("Update it to match this Vértice.", "Actualízala para que coincida con este Vértice.")), "extension-update")
    } else {
        return item(Level::Ok, name, bundled, "");
    };
    it.action = action.into();
    it
}

fn writable(dir: &Path) -> bool {
    let f = dir.join(".write-test");
    let ok = std::fs::write(&f, b"x").is_ok();
    let _ = std::fs::remove_file(f);
    ok
}

pub fn run(app: &AppHandle) -> Vec<DiagItem> {
    let core: Arc<Core> = app.state::<Arc<Core>>().inner().clone();
    let mut out = Vec::new();

    // VS Code, as open.ps1 looks for it.
    let code = in_path(&["code.cmd"]).or_else(|| {
        let p = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(r"Programs\Microsoft VS Code\bin\code.cmd");
        p.is_file().then_some(p)
    });
    out.push(match &code {
        Some(p) => item(Level::Ok, "VS Code", p.display().to_string(), ""),
        None => item(
            Level::Error,
            "VS Code",
            tr("code.cmd not found", "No encontré code.cmd"),
            tr(
                "Install VS Code (with the \"Add to PATH\" option) or reinstall it for the current user.",
                "Instala VS Code (con la opción «Agregar a PATH») o reinstálalo para el usuario actual.",
            ),
        ),
    });

    // The tools: the VS Code extension or the command line.
    for (name, ext, bins, needed) in
        [("Claude Code", "anthropic.claude-code-", ["claude.exe", "claude.cmd"], true), ("Codex", "openai.chatgpt-", ["codex.exe", "codex.cmd"], false)]
    {
        let e = extension(ext);
        let b = in_path(&bins);
        out.push(match (e, b) {
            (Some(v), _) => item(Level::Ok, name, format!("{} {v}", tr("VS Code extension", "Extensión de VS Code")), ""),
            (None, Some(p)) => item(Level::Ok, name, format!("{}: {}", tr("Command line", "Línea de comandos"), p.display()), ""),
            (None, None) if needed => item(
                Level::Error,
                name,
                tr("Neither the extension nor the command was found", "No encontré la extensión ni el comando"),
                tr("Install the Claude Code extension in VS Code.", "Instala la extensión de Claude Code en VS Code."),
            ),
            (None, None) => item(Level::Info, name, tr("Not installed", "No está instalado"), tr("Only needed if you use Codex.", "Solo hace falta si usas Codex.")),
        });
    }

    let ps = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    out.push(if ps.is_file() {
        item(Level::Ok, "PowerShell", tr("Opens VS Code with each project's account", "Abre VS Code con la cuenta de cada proyecto"), "")
    } else {
        item(
            Level::Error,
            "PowerShell",
            tr("powershell.exe not found", "No encontré powershell.exe"),
            tr(
                "Without PowerShell VS Code cannot be opened with an account. Repair Windows or turn it back on in \"Windows Features\".",
                "Sin PowerShell no se puede abrir VS Code con una cuenta. Repara Windows o reactívalo en «Características de Windows».",
            ),
        )
    });

    // This copy and the Vértice extension (see setup.rs).
    let install_name = tr("Installation", "Instalación");
    out.push(if crate::setup::is_installed() {
        item(Level::Ok, install_name, crate::setup::installed_exe().display().to_string(), "")
    } else {
        let me = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
        item(
            Level::Warn,
            install_name,
            format!("{} {me}", tr("Runs without installing, from", "Funciona sin instalar, desde")),
            tr(
                "Exit Vértice (tray menu › Exit) and open that file again: it installs itself in %LOCALAPPDATA%\\Programs\\Vertice, where the VS Code extension looks for it.",
                "Sal de Vértice (menú de la bandeja › Salir) y vuelve a abrir ese archivo: se instala solo en %LOCALAPPDATA%\\Programs\\Vertice, donde lo busca la extensión de VS Code.",
            ),
        )
    });
    if code.is_some() {
        out.push(extension_item());
    }

    let data_name = tr("Data folder", "Carpeta de datos");
    out.push(if writable(&core.data_dir) {
        item(Level::Ok, data_name, core.data_dir.display().to_string(), "")
    } else {
        item(
            Level::Error,
            data_name,
            format!("{} {}", tr("Cannot write to", "No se puede escribir en"), core.data_dir.display()),
            tr("Check the folder's permissions or whether an antivirus blocks it.", "Revisa los permisos de la carpeta o si el antivirus la bloquea."),
        )
    });

    // History of each tool.
    let errors = lock(&core.usage).errors.clone();
    for (key, name, dir) in [
        ("claude", tr("Claude history", "Historial de Claude"), paths::get().claude_projects.clone()),
        ("codex", tr("Codex history", "Historial de Codex"), paths::get().codex_sessions[0].clone()),
    ] {
        out.push(match errors.get(key) {
            Some(e) => item(
                Level::Error,
                name,
                e.clone(),
                tr("Update Vértice: the tool changed its history format.", "Actualiza Vértice: la herramienta cambió el formato de su historial."),
            ),
            None if dir.is_dir() => item(Level::Ok, name, dir.display().to_string(), ""),
            None => item(
                Level::Info,
                name,
                format!("{} {}", tr("Missing:", "No existe"), dir.display()),
                tr("It appears the first time you use the tool.", "Aparece al usar la herramienta por primera vez."),
            ),
        });
    }
    out.push(match &lock(&core.local).gemini_error {
        None => item(Level::Ok, "Gemini (Antigravity)", tr("Quota read", "Cuota leída"), ""),
        Some(e) => item(
            Level::Info,
            "Gemini (Antigravity)",
            e.clone(),
            tr("The Gemini quota is only read while Antigravity is open.", "La cuota de Gemini solo se lee con Antigravity abierto."),
        ),
    });

    // Sign-ins of each account.
    let places = lock(&core.folders).places();
    {
        let local = lock(&core.local);
        for pl in &places {
            for (tool, own, info) in [("Claude", pl.own_claude, local.claude.get(&pl.id)), ("Codex", pl.own_codex, local.codex.get(&pl.id))] {
                let Some(i) = info.filter(|_| own) else { continue };
                // The normal account without Codex is fine: many never use it.
                if tool == "Codex" && pl.id.is_empty() && !i.signed_in {
                    continue;
                }
                let name = if es() { format!("Sesión de {tool} · {}", pl.name) } else { format!("{tool} sign-in · {}", pl.name) };
                out.push(if !i.signed_in {
                    item(
                        Level::Warn,
                        &name,
                        tr("Not signed in", "Sin sesión"),
                        tr("In Accounts, press \"Connect\" and sign in once in that window.", "En Cuentas, pulsa «Conectar» y entra una vez en esa ventana."),
                    )
                } else if let Some(d) = i.auth_age_days.filter(|&d| d >= STALE_DAYS) {
                    item(
                        Level::Warn,
                        &name,
                        if es() { format!("No se renueva desde hace {d} días") } else { format!("Not renewed for {d} days") },
                        tr(
                            "It may have expired: open a project of that account and sign in if asked.",
                            "Puede haber vencido: abre un proyecto de esa cuenta y, si lo pide, inicia sesión.",
                        ),
                    )
                } else {
                    item(Level::Ok, &name, if i.email.is_empty() { tr("Signed in", "Iniciada").to_string() } else { i.email.clone() }, "")
                });
            }
        }
    }

    // Integration with Windows.
    let auto_name = tr("Start with Windows", "Iniciar con Windows");
    out.push(if crate::autostart::enabled() {
        item(Level::Ok, auto_name, tr("On", "Activado"), "")
    } else {
        item(
            Level::Info,
            auto_name,
            tr("Off", "Desactivado"),
            tr(
                "Without it, limit alerts and the automatic backup only work while the app is open.",
                "Sin él, los avisos de límite y la copia automática solo funcionan con la app abierta.",
            ),
        )
    });
    if crate::shell::explorer_present() && !crate::shell::explorer_enabled() {
        out.push(item(
            Level::Warn,
            tr("Explorer menu", "Menú del Explorador"),
            tr("Points to another copy of the app", "Apunta a otra copia de la app"),
            tr("Turn it off and on again in Settings.", "Desactívalo y vuelve a activarlo en Ajustes."),
        ));
    }
    let hk = lock(&HOTKEY_ERRORS).clone();
    let hk_name = tr("Keyboard shortcuts", "Atajos de teclado");
    out.push(if hk.is_empty() {
        item(
            Level::Ok,
            hk_name,
            format!("{} · {} · {}", crate::engine::HOTKEY_LABEL, crate::engine::LAUNCHER_HOTKEY_LABEL, crate::engine::QUICK_HOTKEY_LABEL).replace("Control", "Ctrl"),
            "",
        )
    } else {
        item(
            Level::Warn,
            hk_name,
            format!("{}: {}", tr("Not available", "No disponibles"), hk.join(", ")).replace("Control", "Ctrl"),
            tr("Another program uses that combination: close it and restart Vértice.", "Otro programa usa esa combinación: ciérralo y reinicia Vértice."),
        )
    });

    // Prices.
    let date = crate::pricing::table().date.clone();
    let age = chrono::NaiveDate::parse_from_str(&date, "%Y-%m-%d").ok().map(|d| (chrono::Local::now().date_naive() - d).num_days());
    let prices_name = tr("Price table", "Tabla de precios");
    out.push(match age {
        Some(d) if d > PRICES_STALE_DAYS => item(
            Level::Warn,
            prices_name,
            if es() { format!("Revisada el {date}, hace {d} días") } else { format!("Checked on {date}, {d} days ago") },
            tr(
                "Costs may be out of date: check src-tauri/prices.json or update Vértice.",
                "Los costos pueden estar desactualizados: revisa src-tauri/prices.json o actualiza Vértice.",
            ),
        ),
        _ => item(Level::Ok, prices_name, if es() { format!("Revisada el {date}") } else { format!("Checked on {date}") }, ""),
    });
    out
}
