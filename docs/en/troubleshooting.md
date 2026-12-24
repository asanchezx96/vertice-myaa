# Troubleshooting and version history

[Vértice](../../README.md) · [Documentation](README.md) · [Español](../es/troubleshooting.md)

## Troubleshooting

**First:** Settings › System and privacy › **Check now**. It checks everything needed and says how to fix what fails.

| Symptom | What to do |
|---|---|
| A project opened with the wrong account (e.g. after restarting VS Code) | **⟳ Sync windows** in Projects or in the tray menu. |
| Limits do not change | They are the last ones the tool left: they update when you use it with that account. Check "read … ago". |
| Gemini has no limits | Open Antigravity: its limits are only read while it is open. |
| A card says "unrecognized format" | The tool changed its format; the reader in `usage.rs` / `accounts.rs` needs an update. |
| Ctrl+Alt+U, Ctrl+Alt+P or Ctrl+Alt+J do nothing | Another program owns that shortcut. The app still works from the tray. |
| An account asks to sign in again | **Connect ↗** in Accounts. |
| Totals look wrong | Delete `usage-cache.json` in the data folder; it is rebuilt. |
| The interface is in the wrong language | Settings › General and alerts › Language. |
| "Vértice could not be installed" when opening the `.exe` | The app opened without installing. The reason is in `%TEMP%\vertice-setup.log` (e.g. an antivirus blocking the copy). Exit Vértice and open the `.exe` again. |
| The System check says the VS Code extension is missing | Press **Install** in that row. If VS Code is not found, install it first (with "Add to PATH"). |

**Log:** `vertice.log` in the data folder (startup, errors reading histories or Antigravity, failed VS Code launches, reopenings, backups, restores and alerts). In Settings: **View log** and **Open data folder**.

## Notable changes

- **2026-12-19 — the `.exe` installs itself**: opened from any other folder (a download, a copy someone passed along), it installs itself in `%LOCALAPPDATA%\Programs\Vertice` with its shortcuts, its Installed apps entry and the VS Code extension, and opens the installed copy. `install.ps1` uses the same installer (`setup.ps1`). The System check looks at the installation and the extension, and installs or updates it with a button.
- **2.2.0 — Terminal with the account**: a **>_** button in Projects, the widget and the launcher (**Ctrl+Enter**) opens Windows Terminal (or PowerShell) in the project with its account, so `claude` and `codex` typed there use it.
- **2.1.0 — TypeScript pages and a typed contract**: the pages are strict TypeScript ES modules built with Vite (no more global `window.*` objects); the commands, events and every type they exchange are generated from Rust with tauri-specta; texts live in typed per-language catalogs; ESLint, Prettier, Vitest, clippy, rustfmt and a GitHub Actions workflow check every change. Building needs Node.js.
- **2.1.0 — English code base and bilingual interface**: code, comments, scripts (`install.ps1`, `uninstall.ps1`, `open.ps1`, `install-extension.ps1`), data files and logs in English; interface in English and Spanish with a selector in Settings. Data files and registry keys from earlier versions are migrated on the first start.
- **It used to be called "AI Tokens"** and was built with Electron. The installer removes its shortcuts and folder; the data stays in `%APPDATA%\com.faro.ai-tokens\`.
- **2026-12-15 — no copies of sign-ins**: earlier versions kept copies of sign-ins to switch accounts. Not anymore; those copies (`accounts.dat` and the Codex ones inside `.claude-cuentas`) were deleted. Now each project opens with its account.
- **2026-12-15 — no `--user-data-dir`**: that separate VS Code instance deleted extensions only the user's profile used. They were reinstalled with `code --profile <profile> --install-extension`, and Vértice now always uses the same VS Code.
