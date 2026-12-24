# Getting started

[Vértice](../../README.md) · [Documentation](README.md) · [Español](../es/getting-started.md)

## Requirements

**To use it**

- Windows 10 or 11 (WebView2 ships with Windows 11).
- VS Code, and Claude Code and/or Codex. If something is missing, the [start guide](#connect-your-first-account) helps you get it.
- A Claude or ChatGPT account, or an API key.
- Optional: Antigravity, for the Gemini data.

**To build it**

- Rust with `rustup` and the **MSVC** toolchain.
- **Visual Studio Build Tools** (C++ compiler for Windows).
- **Node.js** 20 or newer (the pages are TypeScript built with Vite; `install.ps1` runs `npm ci` the first time).

## Install from the `.exe` alone

Download `vertice.exe` from the [latest version](https://github.com/asanchezx96/vertice-myaa/releases/latest) (or use a copy someone passed you) and **open it**: it installs itself for your user, with no administrator rights and no questions:

1. It copies itself to `%LOCALAPPDATA%\Programs\Vertice\vertice.exe` and shows up in *Settings › Installed apps* (uninstall it from there).
2. Creates the **Vértice** and **Vértice widget** shortcuts on the desktop and in the Start menu.
3. Opens the installed copy. The file you opened is no longer needed: you can delete it.
4. Installs the [VS Code extension](user-guide.md#vs-code-extension) in every profile. That takes a few more seconds, with the app already open.

If a version was already installed, it closes and replaces it, and keeps your accounts, projects and settings. If the installed one is that same version or a newer one, it only opens it.

- The `.exe` is not signed, so Windows may say "Windows protected your PC": **More info › Run anyway**. The installed copy does not ask again.
- If something fails, a message says so and the app opens anyway, without installing. The details go to `%TEMP%\vertice-setup.log`.
- `vertice.exe --no-install` opens it where it is, without installing it. The VS Code extension will not find it there.
- Afterwards, **Settings › System check** says what is missing (VS Code, Claude Code, the extension…).

### Check the download

GitHub builds each version from the code of its tag and scans it with Microsoft Defender. Its page shows the SHA-256 of the file. To see that yours is the same, in PowerShell, from the folder where you downloaded it:

```powershell
(Get-FileHash .\vertice.exe).Hash
```

### New versions

Vértice tells you when there is a new one, with a notification and a notice at the top of the panel. **See what is new** opens its page: download `vertice.exe` and open it as the first time. It is turned off in **Settings › System and privacy**.

## Build and install

Run every command in PowerShell from the project folder. No administrator rights are needed.

### Install (builds and copies)

```powershell
.\install.ps1
```

The script:

1. Installs the Node packages if they are missing (`npm ci`) and builds in release mode with the Tauri CLI (`npx tauri build --no-bundle`): first the pages (`npm run build` → `dist/`), then the Rust app with them embedded.
2. Runs `setup.ps1`, the same installer the `.exe` carries:
   1. Closes the app if it is running.
   2. Copies it to `%LOCALAPPDATA%\Programs\Vertice\vertice.exe` and registers it in *Installed apps*.
   3. Creates the **Vértice** and **Vértice widget** shortcuts on the desktop and in the Start menu.
   4. If "Start with Windows" was on, points it to the installed copy.
   5. Removes what the previous version ("AI Tokens") left behind and starts the app.
   6. Installs the [VS Code extension](user-guide.md#vs-code-extension) in every profile.

### Install without building again

```powershell
.\install.ps1 -NoBuild     # uses the src-tauri\target\release\vertice.exe already built
```

### Build only

```powershell
npm ci                         # once
npx tauri build --no-bundle    # result: src-tauri\target\release\vertice.exe
```

The pages (`dist/`), `src-tauri/open.ps1` (the script that opens VS Code with each account), `src-tauri/prices.json` and the installer (`setup.ps1`, `uninstall.ps1` and the extension in `vscode/`) are **embedded in the `.exe`** at build time. That is why the built `.exe` can be passed along on its own: [it installs itself when opened](#install-from-the-exe-alone). Opening `src-tauri\target\release\vertice.exe` directly installs it too; debug builds (`npm run tauri dev`) never install themselves.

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
| **Ctrl+Alt+J** | Opens a line to note something, ask for a reminder or ask a question. |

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

1. **Install what is needed** → it lists what is missing (VS Code, Claude Code or Codex, the Vértice extension) with a button to get each one. When you are done, press **Check again**.
2. **Connect an account** → *Accounts* › **Connect ↗** in your usual one, or **+ New account** to have another (see [Accounts](user-guide.md#manage-accounts)). If you pay with an API key, see [Use an API key](user-guide.md#use-an-api-key).
3. **Add a project** → *Projects* › **+ Add folder** or **+ Workspace**, and choose its account.
4. **Start working** → **Open**, or **Ctrl+Alt+P** and type its name, and ask the AI for something.

To change the language: *Settings* › *General and alerts* › **Language** (English / Español). With no choice saved, Vértice follows the Windows display language.
