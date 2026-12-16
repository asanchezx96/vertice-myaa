//! Where each tool keeps its history (and, for the account pages, its sign-in place).
use std::path::PathBuf;
use std::sync::OnceLock;

pub struct Paths {
    /// The normal sign-in places: ~/.claude and ~/.codex.
    pub claude_dir: PathBuf,
    pub codex_dir: PathBuf,
    pub claude_projects: PathBuf,
    /// ~/.claude.json: Claude Code's global config for the normal place.
    pub claude_global: PathBuf,
    pub codex_sessions: [PathBuf; 2],
    pub gemini_daemon: PathBuf,
    pub gemini_conversations: [PathBuf; 2],
    /// Extra accounts: ~/.claude-cuentas/<id>/{claude,codex} (see folders.rs).
    pub accounts_base: PathBuf,
}

/// `<sub>` inside every extra account's folder (~/.claude-cuentas/*/<sub>), e.g. "claude/projects".
pub fn in_profiles(sub: &str) -> Vec<PathBuf> {
    std::fs::read_dir(&get().accounts_base)
        .map(|rd| rd.flatten().map(|d| d.path().join(sub)).filter(|p| p.is_dir()).collect())
        .unwrap_or_default()
}

pub fn get() -> &'static Paths {
    static P: OnceLock<Paths> = OnceLock::new();
    P.get_or_init(|| {
        let home = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .unwrap_or_default();
        // The app is started without CLAUDE_CONFIG_DIR / CODEX_HOME (open.ps1 sets them only
        // for the VS Code window it opens), so the normal places are the default ones.
        let claude_dir = home.join(".claude");
        let codex_dir = home.join(".codex");
        let gemini = home.join(".gemini");
        Paths {
            claude_projects: claude_dir.join("projects"),
            claude_global: home.join(".claude.json"),
            codex_sessions: [codex_dir.join("sessions"), codex_dir.join("archived_sessions")],
            gemini_daemon: gemini.join("antigravity").join("daemon"),
            gemini_conversations: [
                gemini.join("antigravity").join("conversations"),
                gemini.join("antigravity-cli").join("conversations"),
            ],
            accounts_base: home.join(".claude-cuentas"),
            claude_dir,
            codex_dir,
        }
    })
}
