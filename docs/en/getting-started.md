# Getting started

[Vértice](../../README.md) · [Documentation](README.md) · [Español](../es/getting-started.md)

## Requirements

**To use it**

- Windows 10 or 11 (WebView2 ships with Windows 11).
- VS Code, and Claude Code and/or Codex installed.
- Optional: Antigravity, for the Gemini data.

**To build it**

- Rust with `rustup` and the **MSVC** toolchain.
- **Visual Studio Build Tools** (C++ compiler for Windows).
- **Node.js** 20 or newer (the pages are TypeScript built with Vite; `install.ps1` runs `npm ci` the first time).

## Build and install

Run every command in PowerShell from the project folder. No administrator rights are needed.

### Install (builds and copies)

```powershell
.\install.ps1
```

The script:

1. Installs the Node packages if they are missing (`npm ci`) and builds in release mode with the Tauri CLI (`npx tauri build --no-bundle`): first the pages (`npm run build` → `dist/`), then the Rust app with them embedded.
2. Closes the app if it is running.
3. Copies it to `%LOCALAPPDATA%\Programs\Vertice\vertice.exe`.
4. Creates the **Vértice** and **Vértice widget** shortcuts on the desktop and in the Start menu.
5. If "Start with Windows" was on, points it to the installed copy.
6. Installs the [VS Code extension](user-guide.md#vs-code-extension) in every profile.
7. Removes what the previous version ("AI Tokens") left behind and starts the app.

### Install without building again

```powershell
.\install.ps1 -NoBuild     # uses the src-tauri\target\release\vertice.exe already built
```

### Build only

```powershell
npm ci                         # once
npx tauri build --no-bundle    # result: src-tauri\target\release\vertice.exe
```

The pages (`dist/`), `src-tauri/open.ps1` (the script that opens VS Code with each account) and `src-tauri/prices.json` are **embedded in the `.exe`** at build time.

> Use the Tauri CLI, not a plain `cargo build --release`: without it the app is built to load the pages from the development server (`http://localhost:1420`).

### Uninstall

```powershell
.\uninstall.ps1               # removes app, shortcuts, start with Windows, Explorer menu and extension
.\uninstall.ps1 -DeleteData   # also deletes the settings (%APPDATA%\com.faro.ai-tokens)
.\uninstall.ps1 -Yes          # does not ask
```

> `uninstall.ps1` **never** touches your accounts' sign-ins (`%USERPROFILE%\.claude-cuentas`, `~/.claude`, `~/.codex`): they belong to Claude Code and Codex. Delete them by hand if you no longer want them.

## Starting it

| How | What opens |
|---|---|
| **Vértice** shortcut (desktop or Start menu) | The app with the panel. |
| **Vértice widget** shortcut | The app with only the floating widget. |
| **Start with Windows** (Settings) | The app in the tray when the computer starts; the widget shows unless you hid it. |
| **Ctrl+Alt+U** | Shows or hides the panel. |

### Command line

| Argument | Use |
|---|---|
| *(none)* | Opens the app with the panel. |
| `--widget` | Opens the app with only the widget. |
| `--hidden` | Starts in the tray with no window. |
| `--open <path>` | Opens that folder or workspace in VS Code with its account (used by the Explorer menu and the Start-menu shortcuts). |
| `--reopen <path>` | Closes and reopens that VS Code window with its account (used by the VS Code extension; `--reabrir` still works). |

Only **one instance** runs: a second launch hands its arguments to the one in the tray and quits.

## Connect your first account

While something is missing, **Home** shows a **Getting started** guide (it can be hidden):

1. **Connect an account** → *Accounts* › **+ New account** › **Connect ↗** (see [Accounts](user-guide.md#manage-accounts)).
2. **Add a project** → *Projects* › **+ Add folder** or **+ Workspace**, and choose its account.
3. **Use it** → **Open**, or **Ctrl+Alt+P** and type its name.

To change the language: *Settings* › *General and alerts* › **Language** (English / Español). With no choice saved, Vértice follows the Windows display language.
