//! Accounts and the folders/workspaces that open with each one.
//!
//! An account here is a sign-in place, not a saved login:
//!  - the normal one ("" id): ~/.claude and ~/.codex, what VS Code uses as always;
//!  - each extra one: ~/.claude-cuentas/<id>/claude and/or .../codex. The user signs in
//!    once inside Claude Code / Codex in a window opened with that account, and the tool
//!    keeps (and refreshes) its own login there. The app never touches those logins.
//!
//! An extra account can have its own Claude, its own Codex or both; a tool it does not
//! have uses the normal one.
//!
//! "Open" opens the folder in a new window of the user's own VS Code; open.ps1
//! (src-tauri/open.ps1, embedded at build time) gives that window CLAUDE_CONFIG_DIR /
//! CODEX_HOME. VS Code hands the command line's environment only to the window it opens,
//! so the other windows keep their accounts.
//! Gemini cannot be chosen: Antigravity keeps one login per Windows user.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::i18n::tr;
use crate::paths;
use crate::util::{now_ms, read_json, str_at, write_atomic, Result};

const SCRIPT: &str = include_str!("../open.ps1");
/// Colour that tells the accounts apart in the panel (by account id).
const COLORS: [&str; 6] = ["#7a2e2e", "#2e5a7a", "#3d6b35", "#6b4a8a", "#8a6a1f", "#2f6f6a"];

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Profile {
    pub id: String,
    pub name: String,
    /// Has its own Claude / Codex sign-in place (otherwise uses the normal one).
    pub claude: bool,
    pub codex: bool,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
struct Entry {
    path: PathBuf,
    /// Account id ("" = the normal one).
    profile: String,
    /// Older folders.json (saved-login ids), read once for the migration.
    #[serde(skip_serializing)]
    account: String,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Config {
    entries: Vec<Entry>,
    profiles: Vec<Profile>,
    /// Name shown for the normal account.
    normal_name: String,
    /// One Start-menu shortcut per entry (see shell.rs).
    start_menu: bool,
    /// The Explorer menu and the shortcuts were set up once; from then on they follow the
    /// switches in Settings.
    shell_ready: bool,
    /// What the user pays per month (USD) for each sign-in place: "<account id>|claude".
    plans: std::collections::BTreeMap<String, f64>,
    /// Older folders.json: the saved login of the normal VS Code.
    #[serde(skip_serializing)]
    normal: serde_json::Value,
}

/// A sign-in place to read: (account id, Claude dir, Codex dir, own Claude, own Codex).
pub struct Place {
    pub id: String,
    pub name: String,
    pub claude_dir: PathBuf,
    pub codex_dir: PathBuf,
    pub own_claude: bool,
    pub own_codex: bool,
}

#[derive(Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct EntryView {
    path: String,
    name: String,
    kind: &'static str,
    exists: bool,
    profile: String,
    /// The chosen account was deleted.
    missing: bool,
    color: Option<&'static str>,
    /// Resolved folders listed inside a `.code-workspace` file (empty for normal folders).
    workspace_folders: Vec<String>,
}

#[derive(Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ProfileView {
    id: String,
    name: String,
    claude: bool,
    codex: bool,
    color: Option<&'static str>,
}

#[derive(Serialize, specta::Type)]
pub struct Suggestion {
    pub path: String,
    pub name: String,
    pub tokens: i64,
}

#[derive(Serialize, Default, Debug, PartialEq, specta::Type)]
pub struct GitInfo {
    pub branch: String,
    /// Files changed or not tracked.
    pub changes: u32,
    /// Commits not pushed / not pulled (None: no upstream).
    pub ahead: Option<u32>,
    pub behind: Option<u32>,
}

/// Reads `git status --porcelain=v2 --branch`.
pub fn parse_git(out: &str) -> GitInfo {
    let mut g = GitInfo::default();
    for l in out.lines() {
        if let Some(b) = l.strip_prefix("# branch.head ") {
            g.branch = if b == "(detached)" { tr("(no branch)", "(sin rama)").into() } else { b.into() };
        } else if let Some(ab) = l.strip_prefix("# branch.ab ") {
            let mut it = ab.split(' ');
            g.ahead = it.next().and_then(|a| a.trim_start_matches('+').parse().ok());
            g.behind = it.next().and_then(|b| b.trim_start_matches('-').parse().ok());
        } else if !l.starts_with('#') && !l.is_empty() {
            g.changes += 1;
        }
    }
    g
}

fn git_info(dir: &Path) -> Option<GitInfo> {
    if !dir.join(".git").exists() {
        return None;
    }
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(dir).args(["status", "--porcelain=v2", "--branch"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().ok().filter(|o| o.status.success())?;
    Some(parse_git(&String::from_utf8_lossy(&out.stdout)))
}

#[derive(Serialize, specta::Type)]
pub struct View {
    profiles: Vec<ProfileView>,
    entries: Vec<EntryView>,
    /// Monthly price (USD) by "<account id>|<tool>".
    #[specta(type = std::collections::BTreeMap<String, specta_typescript::Number>)]
    plans: std::collections::BTreeMap<String, f64>,
}

/// A file the tool puts in front of every message of a project, with its rough size.
#[derive(Serialize, Clone, Debug, specta::Type)]
pub struct MemoryFile {
    pub file: String,
    pub tokens: i64,
}

#[derive(Serialize, Default, Debug, specta::Type)]
pub struct ProjectMemory {
    pub claude: Vec<MemoryFile>,
    pub codex: Vec<MemoryFile>,
}

/// Rough token count of a text file: ~4 characters per token. None if missing or empty.
fn tokens_of(file: &Path, max_lines: Option<usize>) -> Option<MemoryFile> {
    let text = fs::read_to_string(file).ok()?;
    let chars = match max_lines {
        Some(n) => text.lines().take(n).map(|l| l.chars().count() + 1).sum(),
        None => text.chars().count(),
    };
    (chars > 0).then(|| MemoryFile { file: file.display().to_string(), tokens: (chars as i64 + 3) / 4 })
}

/// Claude Code's folder name for a project: every character that is not a letter or a
/// digit becomes '-' (C:\proyectos\alex → C--proyectos-alex).
pub fn claude_project_slug(p: &Path) -> String {
    p.to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

/// What Claude Code and Codex load with every message of a project in `dir`:
///  - Claude: CLAUDE.md / CLAUDE.local.md of the folder and each parent, .claude/CLAUDE.md
///    and .claude/rules/*.md of the folder, the account's own CLAUDE.md and the project's
///    auto memory (MEMORY.md, its first 200 lines);
///  - Codex: the account's AGENTS.md and AGENTS.md from the repository root down to the folder.
pub fn project_memory(dir: &Path, claude_dir: &Path, codex_dir: &Path) -> ProjectMemory {
    let mut m = ProjectMemory::default();
    let mut up: Vec<&Path> = dir.ancestors().collect();
    for d in &up {
        for f in ["CLAUDE.md", "CLAUDE.local.md"] {
            m.claude.extend(tokens_of(&d.join(f), None));
        }
    }
    m.claude.extend(tokens_of(&dir.join(".claude").join("CLAUDE.md"), None));
    if let Ok(rd) = fs::read_dir(dir.join(".claude").join("rules")) {
        let mut rules: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "md")).collect();
        rules.sort();
        m.claude.extend(rules.iter().filter_map(|r| tokens_of(r, None)));
    }
    m.claude.extend(tokens_of(&claude_dir.join("CLAUDE.md"), None));
    m.claude.extend(tokens_of(&claude_dir.join("projects").join(claude_project_slug(dir)).join("memory").join("MEMORY.md"), Some(200)));
    // Codex: from the repository root (the closest folder with .git) down to `dir`.
    if let Some(root) = up.iter().position(|d| d.join(".git").exists()) {
        up.truncate(root + 1);
    } else {
        up.truncate(1);
    }
    m.codex.extend(tokens_of(&codex_dir.join("AGENTS.md"), None));
    for d in up.iter().rev() {
        m.codex.extend(tokens_of(&d.join("AGENTS.override.md"), None).or_else(|| tokens_of(&d.join("AGENTS.md"), None)));
    }
    m
}

pub struct Folders {
    file: PathBuf,
    script_path: PathBuf,
    cfg: Config,
}

pub fn slug_of(key: &str) -> String {
    format!("c{}", &sha1_smol::Sha1::from(key).digest().to_string()[..10])
}

fn color_of(slug: &str) -> &'static str {
    let h = slug.chars().fold(0u32, |h, c| (h * 31 + c as u32) % 9973);
    COLORS[h as usize % COLORS.len()]
}

fn same(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// `p` is `base` or somewhere inside it.
pub fn within(p: &Path, base: &Path) -> bool {
    let (p, b) = (p.to_string_lossy().to_lowercase(), base.to_string_lossy().to_lowercase());
    let b = b.trim_end_matches('\\');
    p == b || p.strip_prefix(b).is_some_and(|rest| rest.starts_with('\\'))
}

fn is_workspace(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("code-workspace"))
}

fn display_name(p: &Path) -> String {
    let f = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string());
    f.strip_suffix(".code-workspace").unwrap_or(&f).to_string()
}

fn profile_dir(id: &str) -> PathBuf {
    paths::get().accounts_base.join(id)
}

/// An added project that is still there.
#[derive(Debug, Clone)]
pub struct Project {
    pub name: String,
    /// Its folder (the one of a .code-workspace file) and those of the workspace outside it.
    pub dirs: Vec<PathBuf>,
    /// The repositories inside them, when it is made of several: people call them by their name.
    pub parts: Vec<PathBuf>,
}

impl Project {
    fn new(name: String, dirs: Vec<PathBuf>) -> Project {
        let mut parts = Vec::new();
        for d in &dirs {
            if d.join(".git").exists() {
                if dirs.len() > 1 {
                    parts.push(d.clone());
                }
                continue;
            }
            repos_in(d, 2, &mut parts);
        }
        parts.sort();
        parts.truncate(20);
        Project { name, dirs, parts }
    }
}

/// The repositories inside `dir`, also the ones in a folder of it (`company\product\api`): one
/// that is not found is taken for a project the user has not added.
fn repos_in(dir: &Path, levels: u8, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name();
        if name.to_string_lossy().starts_with('.') || name == "node_modules" {
            continue;
        }
        let p = e.path();
        if p.join(".git").exists() {
            out.push(p);
        } else if levels > 1 && e.file_type().is_ok_and(|t| t.is_dir()) {
            repos_in(&p, levels - 1, out);
        }
    }
}

/// The name of a folder.
pub fn folder_name(p: &Path) -> String {
    p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// PowerShell text that gives the terminal its account: the shell sets the variables itself,
/// because a Windows Terminal that is already running opens the tab in its own process,
/// with its own environment, not the one of the command that asked for it.
fn terminal_script(dir: &Path, title: &str, account: &str, vars: &[(&str, PathBuf)]) -> String {
    let q = |s: &str| format!("'{}'", s.replace('\'', "''"));
    let mut s = String::from("Remove-Item Env:CLAUDE_CONFIG_DIR, Env:CODEX_HOME -ErrorAction SilentlyContinue\n");
    for (k, v) in vars {
        s += &format!("$env:{k} = {}\n", q(&v.to_string_lossy()));
    }
    s += &format!("Set-Location -LiteralPath {}\n", q(&dir.to_string_lossy()));
    s += &format!("$Host.UI.RawUI.WindowTitle = {}\n", q(title));
    s += &format!("Write-Host {} -ForegroundColor DarkGray\n", q(&format!("Vértice · {}: {account}", tr("account", "cuenta"))));
    s
}

/// The first of these found in PATH. wt.exe is an app execution alias (a reparse point that
/// `is_file` does not follow), so the link itself is enough.
pub fn in_path(names: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    names.iter().find_map(|n| std::env::split_paths(&path).map(|d| d.join(n)).find(|p| fs::symlink_metadata(p).is_ok_and(|m| !m.is_dir())))
}

fn spawn_terminal(dir: &Path, script: &str) -> std::io::Result<()> {
    use base64::Engine;
    // -EncodedCommand: no quoting to get wrong, and Windows Terminal does not split it at ';'.
    let utf16: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let encoded = base64::engine::general_purpose::STANDARD.encode(utf16);
    let shell = in_path(&["pwsh.exe"]).unwrap_or_else(|| PathBuf::from("powershell.exe"));
    let shell_args = ["-NoLogo", "-NoExit", "-EncodedCommand", encoded.as_str()];
    if let Some(wt) = in_path(&["wt.exe"]) {
        let ok = Command::new(wt).arg("-d").arg(dir).arg(&shell).args(shell_args).current_dir(dir).env_remove("CLAUDE_CONFIG_DIR").env_remove("CODEX_HOME").spawn();
        if ok.is_ok() {
            return Ok(());
        }
    }
    let mut cmd = Command::new(&shell);
    cmd.args(shell_args).current_dir(dir).env_remove("CLAUDE_CONFIG_DIR").env_remove("CODEX_HOME");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        cmd.creation_flags(CREATE_NEW_CONSOLE);
    }
    cmd.spawn().map(|_| ())
}

/// Creates the sign-in places an account needs. Codex also gets the user's settings
/// (config.toml, AGENTS.md: preferences, not logins) so it behaves the same.
fn prepare_dirs(p: &Profile) -> Result<()> {
    let base = profile_dir(&p.id);
    if p.claude {
        fs::create_dir_all(base.join("claude"))?;
    }
    if p.codex {
        let dir = base.join("codex");
        fs::create_dir_all(&dir)?;
        for f in ["config.toml", "AGENTS.md"] {
            let (from, to) = (paths::get().codex_dir.join(f), dir.join(f));
            if from.exists() && !to.exists() {
                let _ = fs::copy(from, to);
            }
        }
    }
    Ok(())
}

impl Folders {
    pub fn load(file: PathBuf, data_dir: &Path) -> Self {
        let cfg = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let mut f = Folders { file, script_path: data_dir.join("open.ps1"), cfg };
        if f.migrate() {
            let _ = f.save();
        }
        f
    }

    /// From saved logins to sign-in places: every folder in ~/.claude-cuentas becomes an
    /// account (named after who is signed in there), and each folder goes to the account
    /// whose Claude login was the one chosen for it.
    fn migrate(&mut self) -> bool {
        if !self.cfg.profiles.is_empty() || !self.cfg.entries.iter().any(|e| !e.account.is_empty()) {
            return false;
        }
        let uuid = |id: &str| id.split(':').next().unwrap_or("").to_string();
        let normal = self.cfg.normal.get("claude").and_then(|v| v.as_str()).map(uuid).unwrap_or_default();
        let mut owners: Vec<(String, String)> = Vec::new(); // (account uuid, profile id)
        if let Ok(rd) = fs::read_dir(&paths::get().accounts_base) {
            for d in rd.flatten().filter(|d| d.path().join("claude").is_dir()) {
                let id = d.file_name().to_string_lossy().into_owned();
                let g = read_json(&d.path().join("claude").join(".claude.json"));
                let acc = g.as_ref().and_then(|g| g.get("oauthAccount"));
                let email = acc.and_then(|a| str_at(a, &["emailAddress"])).unwrap_or(&id).to_string();
                if let Some(u) = acc.and_then(|a| str_at(a, &["accountUuid"])) {
                    owners.push((u.to_string(), id.clone()));
                }
                self.cfg.profiles.push(Profile { id, name: email, claude: true, codex: false });
            }
        }
        for e in &mut self.cfg.entries {
            let u = uuid(&e.account);
            e.profile = if u == normal { String::new() } else { owners.iter().find(|o| o.0 == u).map(|o| o.1.clone()).unwrap_or_default() };
            e.account.clear();
        }
        true
    }

    fn save(&self) -> Result<()> {
        Ok(write_atomic(&self.file, &serde_json::to_vec_pretty(&self.cfg)?)?)
    }

    fn profile(&self, id: &str) -> Option<&Profile> {
        self.cfg.profiles.iter().find(|p| p.id == id)
    }

    pub fn normal_name(&self) -> &str {
        if self.cfg.normal_name.is_empty() {
            "Normal"
        } else {
            &self.cfg.normal_name
        }
    }

    /// Every sign-in place to read: the normal one first.
    pub fn places(&self) -> Vec<Place> {
        let p = paths::get();
        let mut out =
            vec![Place { id: String::new(), name: self.normal_name().into(), claude_dir: p.claude_dir.clone(), codex_dir: p.codex_dir.clone(), own_claude: true, own_codex: true }];
        for pr in &self.cfg.profiles {
            let base = profile_dir(&pr.id);
            out.push(Place {
                id: pr.id.clone(),
                name: pr.name.clone(),
                claude_dir: if pr.claude { base.join("claude") } else { p.claude_dir.clone() },
                codex_dir: if pr.codex { base.join("codex") } else { p.codex_dir.clone() },
                own_claude: pr.claude,
                own_codex: pr.codex,
            });
        }
        out
    }

    pub fn view(&self) -> View {
        let mut profiles = vec![ProfileView { id: String::new(), name: self.normal_name().into(), claude: true, codex: true, color: None }];
        profiles.extend(self.cfg.profiles.iter().map(|p| ProfileView { id: p.id.clone(), name: p.name.clone(), claude: p.claude, codex: p.codex, color: Some(color_of(&p.id)) }));
        let entries = self
            .cfg
            .entries
            .iter()
            .map(|e| {
                let missing = !e.profile.is_empty() && self.profile(&e.profile).is_none();
                let ws_folders = if is_workspace(&e.path) { workspace_folders(&e.path).into_iter().map(|p| p.display().to_string()).collect() } else { Vec::new() };
                EntryView {
                    path: e.path.display().to_string(),
                    name: display_name(&e.path),
                    kind: if is_workspace(&e.path) { "workspace" } else { "folder" },
                    exists: e.path.exists(),
                    profile: e.profile.clone(),
                    missing,
                    color: (!e.profile.is_empty() && !missing).then(|| color_of(&e.profile)),
                    workspace_folders: ws_folders,
                }
            })
            .collect();
        View { profiles, entries, plans: self.cfg.plans.clone() }
    }

    /// Monthly price of a sign-in place's plan (`tool` = "claude" | "codex"); None clears it.
    pub fn set_plan(&mut self, id: &str, tool: &str, usd: Option<f64>) -> Result<()> {
        self.check(id)?;
        if !matches!(tool, "claude" | "codex") {
            crate::bail!("{}", tr("Unknown tool", "Herramienta desconocida"));
        }
        let key = format!("{id}|{tool}");
        match usd.filter(|v| v.is_finite() && *v > 0.0) {
            Some(v) => self.cfg.plans.insert(key, (v * 100.0).round() / 100.0),
            None => self.cfg.plans.remove(&key),
        };
        self.save()
    }

    /// The account that opens `path` ("" = the normal one) and whether that account still exists.
    pub fn account_of(&self, path: &str) -> (String, bool) {
        let id = self.owner(Path::new(path)).map(|e| e.profile.clone()).unwrap_or_default();
        let ok = id.is_empty() || self.profile(&id).is_some();
        (id, ok)
    }

    /// What each added folder loads with every message (see project_memory).
    pub fn memory(&self) -> std::collections::BTreeMap<String, ProjectMemory> {
        let places = self.places();
        self.cfg
            .entries
            .iter()
            .filter(|e| e.path.is_dir())
            .map(|e| {
                let pl = places.iter().find(|p| p.id == e.profile).unwrap_or(&places[0]);
                (e.path.display().to_string(), project_memory(&e.path, &pl.claude_dir, &pl.codex_dir))
            })
            .collect()
    }

    fn check(&self, profile: &str) -> Result<()> {
        if !profile.is_empty() && self.profile(profile).is_none() {
            crate::bail!("{}", tr("That account no longer exists", "Esa cuenta ya no existe"));
        }
        Ok(())
    }

    // ---- accounts ----

    pub fn add_profile(&mut self, name: &str, claude: bool, codex: bool) -> Result<String> {
        let name = name.trim();
        if name.is_empty() {
            crate::bail!("{}", tr("Give the account a name", "Ponle un nombre a la cuenta"));
        }
        if !claude && !codex {
            crate::bail!("{}", tr("Choose at least Claude or Codex", "Elige al menos Claude o Codex"));
        }
        let p = Profile { id: slug_of(&format!("{name}|{}", now_ms())), name: name.into(), claude, codex };
        prepare_dirs(&p)?;
        let id = p.id.clone();
        self.cfg.profiles.push(p);
        self.save()?;
        Ok(id)
    }

    pub fn rename_profile(&mut self, id: &str, name: &str) -> Result<()> {
        let name = name.trim().to_string();
        if name.is_empty() {
            crate::bail!("{}", tr("The name cannot be empty", "El nombre no puede quedar vacío"));
        }
        if id.is_empty() {
            self.cfg.normal_name = name;
        } else {
            self.cfg.profiles.iter_mut().find(|p| p.id == id).ok_or(tr("That account no longer exists", "Esa cuenta ya no existe"))?.name = name;
        }
        self.save()?;
        self.sync_shortcuts();
        Ok(())
    }

    pub fn set_profile_tools(&mut self, id: &str, claude: bool, codex: bool) -> Result<()> {
        if !claude && !codex {
            crate::bail!("{}", tr("An account needs its own Claude or Codex at least", "Una cuenta necesita al menos Claude o Codex propio"));
        }
        let p = self.cfg.profiles.iter_mut().find(|p| p.id == id).ok_or(tr("That account no longer exists", "Esa cuenta ya no existe"))?;
        p.claude = claude;
        p.codex = codex;
        prepare_dirs(&p.clone())?;
        self.save()
    }

    /// Forgets the account; its folders go back to the normal one. The sign-in place stays
    /// on disk (returned, so the page can say where).
    pub fn remove_profile(&mut self, id: &str) -> Result<String> {
        if id.is_empty() {
            crate::bail!("{}", tr("The normal account cannot be removed", "La cuenta normal no se puede quitar"));
        }
        self.check(id)?;
        self.cfg.profiles.retain(|p| p.id != id);
        for e in self.cfg.entries.iter_mut().filter(|e| e.profile == id) {
            e.profile.clear();
        }
        self.save()?;
        self.sync_shortcuts();
        Ok(profile_dir(id).display().to_string())
    }

    // ---- folders ----

    fn find(&mut self, p: &str) -> Result<&mut Entry> {
        let p = Path::new(p);
        self.cfg.entries.iter_mut().find(|e| same(&e.path, p)).ok_or_else(|| tr("That folder is not in the list", "Esa carpeta no está en la lista").into())
    }

    pub fn add(&mut self, paths: Vec<PathBuf>, profile: &str) -> Result<usize> {
        self.check(profile)?;
        let mut added = 0;
        for p in paths {
            if !self.cfg.entries.iter().any(|e| same(&e.path, &p)) {
                self.cfg.entries.push(Entry { path: p, profile: profile.into(), ..Default::default() });
                added += 1;
            }
        }
        self.cfg.entries.sort_by_key(|e| e.path.file_name().map(|n| n.to_string_lossy().to_lowercase()));
        self.save()?;
        self.sync_shortcuts();
        Ok(added)
    }

    pub fn set_entry(&mut self, path: &str, profile: &str) -> Result<()> {
        self.check(profile)?;
        self.find(path)?.profile = profile.to_string();
        self.save()?;
        self.sync_shortcuts();
        Ok(())
    }

    pub fn remove(&mut self, p: &str) -> Result<()> {
        let target = self.find(p)?.path.clone();
        self.cfg.entries.retain(|e| !same(&e.path, &target));
        self.save()?;
        if self.cfg.start_menu {
            crate::shell::sync_start_menu(&self.shortcuts()); // also when the list is now empty
        }
        Ok(())
    }

    /// The added entry that decides the account for `p`: itself, its closest added parent,
    /// or a `.code-workspace` whose `folders` list includes `p` (or a parent of `p`).
    fn owner(&self, p: &Path) -> Option<&Entry> {
        let mut best: Option<(&Entry, usize, bool)> = None; // (entry, matched_len, is_direct)
        for e in &self.cfg.entries {
            if within(p, &e.path) {
                let len = e.path.as_os_str().len();
                if best.is_none_or(|(_, bl, bd)| len > bl || (len == bl && !bd)) {
                    best = Some((e, len, true));
                }
            } else if is_workspace(&e.path) {
                for wf in workspace_folders(&e.path) {
                    if within(p, &wf) {
                        let len = wf.as_os_str().len();
                        if best.is_none_or(|(_, bl, _)| len > bl) {
                            best = Some((e, len, false));
                        }
                    }
                }
            }
        }
        best.map(|(e, _, _)| e)
    }

    /// Opens `path` (an added folder, anything inside one, or any other folder: then with
    /// the normal account) in VS Code with its account.
    pub fn open(&self, path: &str) -> Result<()> {
        let target = PathBuf::from(path);
        if !target.exists() {
            crate::bail!("{}: {path}", tr("The folder no longer exists", "La carpeta ya no existe"));
        }
        let id = self.owner(&target).map(|e| e.profile.clone()).unwrap_or_default();
        if !id.is_empty() && self.profile(&id).is_none() {
            crate::bail!("{}", tr("This folder's account no longer exists: choose another in Projects", "La cuenta de esta carpeta ya no existe: elige otra en Carpetas"));
        }
        let args = self.account_args(&id)?;
        self.launch(&target, &args)
    }

    /// The name of an account and the variables that make the tools use it.
    pub fn account_env(&self, id: &str) -> Result<(String, Vec<(&'static str, PathBuf)>)> {
        self.check(id)?;
        let Some(p) = self.profile(id) else { return Ok((self.normal_name().to_string(), Vec::new())) };
        prepare_dirs(p)?;
        let base = profile_dir(&p.id);
        let mut vars = Vec::new();
        if p.claude {
            vars.push(("CLAUDE_CONFIG_DIR", base.join("claude")));
        }
        if p.codex {
            vars.push(("CODEX_HOME", base.join("codex")));
        }
        Ok((p.name.clone(), vars))
    }

    /// Opens a terminal in `path` (the folder of a .code-workspace file) with the account of
    /// its project, so `claude` and `codex` typed there use it. Windows Terminal if there is
    /// one, otherwise a PowerShell console.
    pub fn open_terminal(&self, path: &str) -> Result<()> {
        let target = PathBuf::from(path);
        if !target.exists() {
            crate::bail!("{}: {path}", tr("The folder no longer exists", "La carpeta ya no existe"));
        }
        let id = self.owner(&target).map(|e| e.profile.clone()).unwrap_or_default();
        if !id.is_empty() && self.profile(&id).is_none() {
            crate::bail!("{}", tr("This folder's account no longer exists: choose another in Projects", "La cuenta de esta carpeta ya no existe: elige otra en Carpetas"));
        }
        let dir = if target.is_file() { target.parent().map(Path::to_path_buf).unwrap_or_else(|| target.clone()) } else { target.clone() };
        let (account, vars) = self.account_env(&id)?;
        let script = terminal_script(&dir, &format!("{} · {account}", display_name(&target)), &account, &vars);
        spawn_terminal(&dir, &script).map_err(|e| format!("{}: {e}", tr("Could not open the terminal", "No se pudo abrir la terminal")).into())
    }

    /// A new VS Code window with no folder and this account, to sign in the first time.
    pub fn open_profile(&self, id: &str) -> Result<()> {
        self.check(id)?;
        let mut args = self.account_args(id)?;
        args.push("-Empty".into());
        self.launch(paths::get().accounts_base.parent().unwrap_or(Path::new("C:\\")), &args)
    }

    fn account_args(&self, id: &str) -> Result<Vec<String>> {
        let mut args = vec!["-Account".to_string()];
        match self.profile(id) {
            None => args.push("personal".into()),
            Some(p) => {
                prepare_dirs(p)?;
                args.push(p.id.clone());
                if p.claude {
                    args.push("-Claude".into());
                }
                if p.codex {
                    args.push("-Codex".into());
                }
            }
        }
        Ok(args)
    }

    /// Folders from the history (`used`: path → tokens of the last days) that are not in the
    /// list and not inside an added one: the most used first, at most `max`.
    pub fn suggestions(&self, used: &[(String, i64)], max: usize) -> Vec<Suggestion> {
        let home = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default();
        let skip = [".claude", ".codex", ".gemini", ".claude-cuentas", "AppData"].map(|d| home.join(d));
        let mut out: Vec<Suggestion> = used
            .iter()
            .map(|(p, t)| (PathBuf::from(p), *t))
            .filter(|(p, _)| {
                p.parent().is_some() // not a drive root
                    && !same(p, &home)
                    && !skip.iter().any(|s| within(p, s))
                    && !std::env::temp_dir().to_str().is_some_and(|t| within(p, Path::new(t)))
                    && self.owner(p).is_none()
                    && p.is_dir()
            })
            .map(|(p, t)| Suggestion { name: display_name(&p), path: p.display().to_string(), tokens: t })
            .collect();
        out.sort_by_key(|s| std::cmp::Reverse(s.tokens));
        out.truncate(max);
        out
    }

    /// The added projects that are still there.
    /// `only`: the paths of the ones to give, all of them if it is empty.
    pub fn projects(&self, only: &[String]) -> Vec<Project> {
        let wanted = |p: &Path| only.is_empty() || only.iter().any(|o| o.to_lowercase() == p.to_string_lossy().to_lowercase());
        let there = self.cfg.entries.iter().map(|e| &e.path).filter(|p| wanted(p) && p.exists());
        there
            .map(|p| {
                let dir = if p.is_file() { p.parent().unwrap_or(p) } else { p }.to_path_buf();
                let more: Vec<PathBuf> = if is_workspace(p) { workspace_folders(p).into_iter().filter(|f| !within(f, &dir) && f.is_dir()).collect() } else { Vec::new() };
                Project::new(display_name(p), std::iter::once(dir).chain(more).collect())
            })
            .collect()
    }

    /// A copy with only the folder list (to run git without holding the real one).
    pub fn clone_for_git(&self) -> Folders {
        let cfg = Config { entries: self.cfg.entries.clone(), profiles: self.cfg.profiles.clone(), ..Default::default() };
        Folders { file: PathBuf::new(), script_path: PathBuf::new(), cfg }
    }

    /// Branch and pending changes of each added folder that is a git repository.
    pub fn git_status(&self) -> std::collections::BTreeMap<String, GitInfo> {
        let dirs: Vec<PathBuf> = self.cfg.entries.iter().map(|e| e.path.clone()).filter(|p| p.is_dir()).collect();
        std::thread::scope(|sc| {
            let jobs: Vec<_> = dirs.iter().map(|d| sc.spawn(move || (d.display().to_string(), git_info(d)))).collect();
            jobs.into_iter().filter_map(|j| j.join().ok()).filter_map(|(p, g)| g.map(|g| (p, g))).collect()
        })
    }

    // ---- Start menu / Explorer (shell.rs) ----

    pub fn start_menu(&self) -> bool {
        self.cfg.start_menu
    }

    /// Shortcut name: the folder's name, plus its parent's when two would clash.
    fn shortcuts(&self) -> Vec<crate::shell::Shortcut> {
        let names: Vec<String> = self.cfg.entries.iter().map(|e| display_name(&e.path)).collect();
        self.cfg
            .entries
            .iter()
            .zip(&names)
            .map(|(e, n)| {
                let clash = names.iter().filter(|m| m.eq_ignore_ascii_case(n)).count() > 1;
                let parent = e.path.parent().and_then(|p| p.file_name()).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
                let account = self.profile(&e.profile).map(|p| p.name.as_str()).unwrap_or(self.normal_name());
                crate::shell::Shortcut {
                    name: if clash { format!("{n} ({parent})") } else { n.clone() },
                    path: e.path.display().to_string(),
                    description: format!("VS Code · {} {account}", tr("account", "cuenta")),
                }
            })
            .collect()
    }

    /// Re-creates the Start-menu shortcuts after the list changed (if they are on).
    pub fn sync_shortcuts(&self) {
        if self.cfg.start_menu {
            crate::shell::sync_start_menu(&self.shortcuts());
        }
    }

    pub fn set_start_menu(&mut self, on: bool) -> Result<()> {
        self.cfg.start_menu = on;
        self.save()?;
        crate::shell::sync_start_menu(&if on { self.shortcuts() } else { Vec::new() });
        Ok(())
    }

    /// First run with this version: turn on both ways of opening without the panel.
    /// Later runs only refresh them (the .exe may have moved).
    pub fn setup_shell(&mut self) {
        if !self.cfg.shell_ready {
            self.cfg.shell_ready = true;
            self.cfg.start_menu = true;
            let _ = crate::shell::set_explorer(true);
            let _ = self.save();
        } else if crate::shell::explorer_present() {
            let _ = crate::shell::set_explorer(true);
        }
        self.sync_shortcuts();
    }

    /// One launcher per added folder with an account of its own, in "-Reopen" mode: each
    /// reopens its folder only if a VS Code window has it open without that account (for
    /// example the windows VS Code restores when it starts). Run them one after the other,
    /// without holding the folder list (see engine::reopen).
    pub fn reopen_jobs(&self) -> Result<Vec<(String, Command)>> {
        let mut out = Vec::new();
        for e in &self.cfg.entries {
            if e.profile.is_empty() || self.profile(&e.profile).is_none() || !e.path.exists() {
                continue;
            }
            let mut args = self.account_args(&e.profile)?;
            args.push("-Reopen".into());
            out.push((display_name(&e.path), self.command(&e.path, &args)?));
        }
        Ok(out)
    }

    /// `path` is open in a VS Code window with another account (the Vértice extension saw it
    /// from inside that window): close it and open it again with its own, without asking.
    pub fn reopen_forced(&self, path: &str) -> Result<Command> {
        let target = PathBuf::from(path);
        if !target.exists() {
            crate::bail!("{}: {path}", tr("The folder no longer exists", "La carpeta ya no existe"));
        }
        let id = self.owner(&target).map(|e| e.profile.clone()).unwrap_or_default();
        if !id.is_empty() && self.profile(&id).is_none() {
            crate::bail!("{}", tr("This folder's account no longer exists: choose another in Projects", "La cuenta de esta carpeta ya no existe: elige otra en Carpetas"));
        }
        let mut args = self.account_args(&id)?;
        args.push("-Force".into());
        self.command(&target, &args)
    }

    fn launch(&self, target: &Path, args: &[String]) -> Result<()> {
        if crate::diag::code_cmd().is_none() {
            crate::bail!("{}", tr("VS Code is not installed: Home says how to get it", "No está instalado VS Code: en Inicio se dice cómo obtenerlo"));
        }
        self.command(target, args)?.spawn().map_err(|e| format!("{}: {e}", tr("Could not open VS Code", "No se pudo abrir VS Code")))?;
        Ok(())
    }

    fn command(&self, target: &Path, args: &[String]) -> Result<Command> {
        // Keep the on-disk copy identical to the embedded one.
        if fs::read_to_string(&self.script_path).ok().as_deref() != Some(SCRIPT) {
            write_atomic(&self.script_path, SCRIPT.as_bytes())?;
        }
        let mut cmd = Command::new("powershell.exe");
        cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"])
            .arg(&self.script_path)
            .arg(target)
            .args(args)
            .args(["-Lang", crate::i18n::lang()])
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("CODEX_HOME");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        Ok(cmd)
    }
}

/// Strips `//` and `/* */` comments and trailing commas from VS Code JSONC files.
fn strip_jsonc(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let b = raw.as_bytes();
    let mut i = 0;
    let mut in_str = false;
    while i < b.len() {
        if in_str {
            let c = b[i] as char;
            out.push(c);
            if b[i] == b'\\' && i + 1 < b.len() {
                i += 1;
                out.push(b[i] as char);
            } else if b[i] == b'"' {
                in_str = false;
            }
            i += 1;
        } else if b[i] == b'"' {
            in_str = true;
            out.push('"');
            i += 1;
        } else if i + 1 < b.len() && b[i] == b'/' && b[i + 1] == b'/' {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
        } else if i + 1 < b.len() && b[i] == b'/' && b[i + 1] == b'*' {
            i += 2;
            while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(b.len());
        } else {
            out.push(b[i] as char);
            i += 1;
        }
    }
    // Remove trailing commas before `}` or `]`.
    let mut clean = String::with_capacity(out.len());
    let chars: Vec<char> = out.chars().collect();
    let mut j = 0;
    let mut s = false;
    while j < chars.len() {
        let c = chars[j];
        if s {
            clean.push(c);
            if c == '\\' && j + 1 < chars.len() {
                j += 1;
                clean.push(chars[j]);
            } else if c == '"' {
                s = false;
            }
            j += 1;
            continue;
        }
        if c == '"' {
            s = true;
            clean.push(c);
            j += 1;
            continue;
        }
        if c == ',' {
            let mut k = j + 1;
            while k < chars.len() && chars[k].is_whitespace() {
                k += 1;
            }
            if k < chars.len() && (chars[k] == '}' || chars[k] == ']') {
                j += 1;
                continue;
            }
        }
        clean.push(c);
        j += 1;
    }
    clean
}

fn clean_path(p: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Resolves the folder paths listed inside a VS Code `.code-workspace` file.
pub fn workspace_folders(ws_file: &Path) -> Vec<PathBuf> {
    let Ok(raw) = fs::read_to_string(ws_file) else { return Vec::new() };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&strip_jsonc(&raw)) else { return Vec::new() };
    let base = ws_file.parent().unwrap_or_else(|| Path::new(""));
    val.get("folders")
        .and_then(|f| f.as_array())
        .into_iter()
        .flatten()
        .filter_map(|item| item.get("path").and_then(|p| p.as_str()))
        .map(|raw_p| {
            let p = Path::new(raw_p);
            if p.is_absolute() {
                clean_path(p)
            } else {
                clean_path(&base.join(p))
            }
        })
        .collect()
}

/// Lists `.code-workspace` files directly inside `dir`.
pub fn find_workspaces_in(dir: &Path) -> Vec<String> {
    let Ok(rd) = fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<String> = rd.flatten().map(|e| e.path()).filter(|p| p.is_file() && is_workspace(p)).map(|p| p.display().to_string()).collect();
    out.sort_by_key(|s| s.to_lowercase());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_script_sets_only_the_account_variables_and_quotes_paths() {
        let dir = Path::new(r"C:\code\it's mine");
        let vars = [("CLAUDE_CONFIG_DIR", PathBuf::from(r"C:\Users\a\.claude-cuentas\work\claude"))];
        let s = terminal_script(dir, "it's mine · Work", "Work", &vars);
        assert!(s.starts_with("Remove-Item Env:CLAUDE_CONFIG_DIR, Env:CODEX_HOME"));
        assert!(s.contains(r"$env:CLAUDE_CONFIG_DIR = 'C:\Users\a\.claude-cuentas\work\claude'"));
        assert!(!s.contains("$env:CODEX_HOME"));
        assert!(s.contains(r"Set-Location -LiteralPath 'C:\code\it''s mine'"));
        // The normal account: no variables at all.
        assert!(!terminal_script(dir, "x", "Normal", &[]).contains("$env:"));
    }

    #[test]
    fn slug_and_color_match_the_powershell_script() {
        // Values produced by the previous (JS) implementation and open.ps1.
        assert_eq!(slug_of("bbb:o"), "ca128750d88");
        assert_eq!(color_of("acme"), "#2f6f6a");
    }

    #[test]
    fn the_repositories_of_a_project_are_found() {
        let dir = std::env::temp_dir().join(format!("vertice-repos-{}", std::process::id()));
        for d in ["web/.git", "web/in/.git", "shop/api/.git", "a/b/c/.git", "node_modules/x/.git", ".old/.git", "docs"] {
            fs::create_dir_all(dir.join(d)).unwrap();
        }
        let p = Project::new("all".into(), vec![dir.clone()]);
        assert_eq!(p.parts, [dir.join("shop").join("api"), dir.join("web")]);
        assert!(Project::new("web".into(), vec![dir.join("web")]).parts.is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn inside_an_added_folder() {
        assert!(within(Path::new("C:\\p\\acme\\store\\api"), Path::new("C:\\P\\Acme")));
        assert!(within(Path::new("C:\\p\\acme"), Path::new("C:\\p\\acme\\")));
        assert!(!within(Path::new("C:\\p\\acme2"), Path::new("C:\\p\\acme")));
    }

    #[test]
    fn memory_files_of_a_project() {
        let base = std::env::temp_dir().join(format!("vertice-mem-{}", std::process::id()));
        let repo = base.join("repo");
        let proj = repo.join("app");
        let (cl, cx) = (base.join("cl"), base.join("cx"));
        for d in [&proj, &cl, &cx, &repo.join(".git"), &proj.join(".claude").join("rules")] {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(proj.join("CLAUDE.md"), "x".repeat(400)).unwrap();
        fs::write(repo.join("CLAUDE.md"), "y".repeat(40)).unwrap();
        fs::write(proj.join(".claude").join("rules").join("a.md"), "z".repeat(8)).unwrap();
        fs::write(cl.join("CLAUDE.md"), "").unwrap(); // empty: not counted
        let mem = cl.join("projects").join(claude_project_slug(&proj)).join("memory");
        fs::create_dir_all(&mem).unwrap();
        fs::write(mem.join("MEMORY.md"), "abc\n".repeat(300)).unwrap(); // only 200 lines load
        fs::write(repo.join("AGENTS.md"), "a".repeat(80)).unwrap();
        fs::write(proj.join("AGENTS.md"), "b".repeat(8)).unwrap();
        fs::write(base.join("AGENTS.md"), "outside the repo").unwrap();
        let m = project_memory(&proj, &cl, &cx);
        let tok: Vec<i64> = m.claude.iter().map(|f| f.tokens).collect();
        assert_eq!(tok, [100, 10, 2, 200]);
        let tok: Vec<i64> = m.codex.iter().map(|f| f.tokens).collect();
        assert_eq!(tok, [20, 2]);
        assert_eq!(claude_project_slug(Path::new(r"c:\proyectos\alex")), "c--proyectos-alex");
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn git_status_lines() {
        let g = parse_git("# branch.oid abc\n# branch.head main\n# branch.upstream origin/main\n# branch.ab +2 -0\n1 .M N... 100644 100644 100644 a b src/x.rs\n? nuevo.txt\n");
        assert_eq!(g, GitInfo { branch: "main".into(), changes: 2, ahead: Some(2), behind: Some(0) });
        let g = parse_git("# branch.head feature\n");
        assert_eq!((g.changes, g.ahead), (0, None));
    }

    #[test]
    fn old_entries_still_load() {
        let c: Config = serde_json::from_str(r#"{"entries":[{"path":"C:\\x","account":"a:b","codex":"z"}],"normal":{"claude":"a:b"}}"#).unwrap();
        assert_eq!(c.entries[0].account, "a:b");
        assert_eq!(c.entries[0].profile, "");
        let out = serde_json::to_string(&c).unwrap();
        assert!(!out.contains("account") && !out.contains("\"normal\""));
    }

    #[test]
    fn workspace_folders_inherit_account() {
        let base = std::env::temp_dir().join(format!("vertice-ws-{}", std::process::id()));
        let sub_a = base.join("app-a");
        let sub_b = base.join("app-b");
        fs::create_dir_all(&sub_a).unwrap();
        fs::create_dir_all(&sub_b).unwrap();
        let ws = base.join("team.code-workspace");
        fs::write(&ws, "{\n  // comment\n  \"folders\": [{ \"path\": \"app-a\" }, { \"path\": \"app-b\" },],\n}").unwrap();
        let f = Folders {
            file: base.join("folders.json"),
            script_path: base.join("open.ps1"),
            cfg: Config {
                entries: vec![
                    Entry { path: ws.clone(), profile: "work".into(), ..Default::default() },
                    Entry { path: sub_b.clone(), profile: "other".into(), ..Default::default() },
                ],
                profiles: vec![
                    Profile { id: "work".into(), name: "Work".into(), claude: true, codex: false },
                    Profile { id: "other".into(), name: "Other".into(), claude: true, codex: false },
                ],
                ..Default::default()
            },
        };
        assert_eq!(f.owner(&sub_a).map(|e| e.profile.as_str()), Some("work"));
        assert_eq!(f.owner(&sub_a.join("src")).map(|e| e.profile.as_str()), Some("work"));
        // Direct entry overrides workspace inheritance on tie/specificity.
        assert_eq!(f.owner(&sub_b).map(|e| e.profile.as_str()), Some("other"));
        let _ = fs::remove_dir_all(base);
    }
}
