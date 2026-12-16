# Vértice

**English** · [Español](README.es.md)

> Usage and plan limits of **Claude Code**, **Codex** and **Gemini (Antigravity)** in the Windows tray, and every project opened in VS Code with **its own account**.

Version 2.1.0 · Windows 10/11 · Tauri 2 + Rust · Interface in English and Spanish

---

## Contents

1. [What it is](#1-what-it-is)
2. [What it is for](#2-what-it-is-for)
3. [Privacy: what it does and does not do](#3-privacy-what-it-does-and-does-not-do)
4. [Requirements](#4-requirements)
5. [Build and install](#5-build-and-install)
6. [Starting it](#6-starting-it)
7. [First steps](#7-first-steps)
8. [Everyday use](#8-everyday-use)
9. [Panel sections](#9-panel-sections)
10. [Accounts](#10-accounts)
11. [Projects (folders)](#11-projects-folders)
12. [VS Code extension](#12-vs-code-extension)
13. [Cloud backup of the settings](#13-cloud-backup-of-the-settings)
14. [Where the data comes from](#14-where-the-data-comes-from)
15. [Estimated cost](#15-estimated-cost)
16. [Files the app keeps](#16-files-the-app-keeps)
17. [Code layout](#17-code-layout)
18. [Languages (i18n)](#18-languages-i18n)
19. [Performance](#19-performance)
20. [Troubleshooting](#20-troubleshooting)
21. [Notable changes](#21-notable-changes)

---

## 1. What it is

**Vértice** is a small Windows tray app that puts in one place:

- **How much you use** the AI coding tools (tokens and estimated cost).
- **How much you have left** of your plan: the 5-hour and weekly limits of each account.
- **Which account each project opens with** in VS Code (for example, one for work and one personal), without signing out and in again.

It is built with **Tauri 2** (Rust engine + HTML/CSS/JS interface with no dependencies) and installs as a single ~5 MB `.exe`.

| Tool | Usage | Limits | Several accounts |
|---|:-:|:-:|:-:|
| Claude Code | ✅ | ✅ | ✅ |
| Codex | ✅ | ✅ | ✅ |
| Gemini (Antigravity) | ✅ (approximate) | ✅ (with Antigravity open) | ❌ only one |

---

## 2. What it is for

| Problem | What Vértice does |
|---|---|
| "How much do I have left before the limit?" | Shows each account's 5-hour and weekly limits, when they reset and, if you go fast, when you would reach 100%. |
| "I got blocked without noticing" | Windows notifications at 80%, at 95% and when the limit resets. |
| "I have a work account and a personal one" | Each project opens in VS Code with its account; several can be open at once. |
| "Is my plan worth it?" | Compares what you pay per month with what your usage would cost at API prices, and counts how often you hit the limit. |
| "Which project or conversation costs the most?" | Usage by project, model and hour of the day, and the most expensive conversations. |
| "This conversation is getting heavy" | Flags conversations over 150K tokens of context, so you can use `/compact` or start a new one. |
| "My weekly limit will go to waste" | "Use it or lose it" alert when less than 6 h are left and you used 60% or less. |

---

## 3. Privacy: what it does and does not do

**It does not read, copy or store passwords or sign-ins.**

- Each account signs in **inside Claude Code or Codex**, with their own flow, and the tool keeps the sign-in.
- Vértice only **reads** what those tools write to show themselves: who is signed in, the limits and the usage history.
- **It calls no server** of Anthropic, OpenAI or Google. The only HTTP request goes to Antigravity, on your own computer.
- To know whether a Claude account is signed in, it only checks that `.credentials.json` exists; **it never opens it**.
- The cloud backup **contains no sign-ins**.

**Why:** Anthropic's terms say other applications may not "collect, store or broker" Claude.ai credentials or tokens. For Gemini, Google's terms forbid switching accounts to extend limits, so only one is supported.

---

## 4. Requirements

**To use it**

- Windows 10 or 11 (WebView2 ships with Windows 11).
- VS Code, and Claude Code and/or Codex installed.
- Optional: Antigravity, for the Gemini data.

**To build it**

- Rust with `rustup` and the **MSVC** toolchain.
- **Visual Studio Build Tools** (C++ compiler for Windows).
- **Node.js** 20 or newer (the pages are TypeScript built with Vite; `install.ps1` runs `npm ci` the first time).

---

## 5. Build and install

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
6. Installs the [VS Code extension](#12-vs-code-extension) in every profile.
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

### Run during development

```powershell
npm run tauri dev                  # Vite dev server + the app; pages reload on save
npm run tauri dev -- -- --widget   # widget only
```

### Tests

```powershell
npm test               # pages (Vitest): formatting, prices, usage sums, project tree, launcher search, catalogs
npm run typecheck      # TypeScript (strict)
npm run lint           # ESLint (typed rules)
npm run format:check   # Prettier
cd src-tauri
cargo test             # histories, limits, alerts, summary, projection, icon, prices, git, backup, language
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

GitHub Actions (`.github/workflows/ci.yml`) runs all of them on every push to `main` and on pull requests, checks that `ui/src/bindings.ts` is up to date and builds the release.

### The page ↔ Rust contract

The pages call the backend only through `ui/src/bindings.ts`, **generated** from the Rust commands and types with [tauri-specta](https://github.com/specta-rs/tauri-specta). Every type the pages receive (`AppState`, `View`, `BackupView`, `DiagItem`…) is a Rust struct deriving `specta::Type`, so a change on one side that the other does not follow fails to compile.

After changing a command or one of those structs:

```powershell
npm run bindings     # = cargo test export_bindings: rewrites ui/src/bindings.ts
```

### Uninstall

```powershell
.\uninstall.ps1               # removes app, shortcuts, start with Windows, Explorer menu and extension
.\uninstall.ps1 -DeleteData   # also deletes the settings (%APPDATA%\com.faro.ai-tokens)
.\uninstall.ps1 -Yes          # does not ask
```

> `uninstall.ps1` **never** touches your accounts' sign-ins (`%USERPROFILE%\.claude-cuentas`, `~/.claude`, `~/.codex`): they belong to Claude Code and Codex. Delete them by hand if you no longer want them.

---

## 6. Starting it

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

---

## 7. First steps

While something is missing, **Home** shows a **Getting started** guide (it can be hidden):

1. **Connect an account** → *Accounts* › **+ New account** › **Connect ↗** (see [Accounts](#10-accounts)).
2. **Add a project** → *Projects* › **+ Add folder** or **+ Workspace**, and choose its account.
3. **Use it** → **Open**, or **Ctrl+Alt+P** and type its name.

To change the language: *Settings* › *General and alerts* › **Language** (English / Español). With no choice saved, Vértice follows the Windows display language.

---

## 8. Everyday use

### Tray icon

- **Click**: shows or hides the panel.
- **Right click**: each account with its 5-hour limit, **the last 5 projects opened** (one click opens them with their account), refresh, reopen projects with their account, widget, start with Windows and quit.
- **Dot colour** in the corner, from the highest limit (5 h or weekly) among all Claude and Codex accounts:

  | Dot | Highest limit |
  |---|---|
  | 🟢 green | below 70% |
  | 🟠 amber | below 90% |
  | 🔴 red | 90% or more |
  | no dot | no data |

- **Closing the panel destroys it** to free memory; the app stays in the tray. To quit: **Quit** in the tray menu.

### Keyboard shortcuts

| Shortcut | Action |
|---|---|
| **Ctrl+Alt+U** | Show/hide the panel. If another program owns it, the app still works from the tray. |
| **Ctrl+Alt+P** | Project launcher (below). |

### Project launcher (Ctrl+Alt+P)

A small box: type part of the name (loose letters in order work, e.g. "fpr" → faro-project), move with **↑/↓** and press **Enter** to open it in VS Code with its account. The ones you open most come first. **Esc** or a click outside closes it.

### Floating widget

A small card always on top, semi-transparent (60%) and fully visible on hover. In one row (Claude | Codex | Gemini) it shows for each tool:

- the 5-hour and weekly limits as bars (Gemini: the quota of the most used model);
- the time until the reset;
- a sparkline of the last 14 days of tokens (input + output) with today's total.

Use:

- **Drag** it anywhere; it remembers the position.
- **Double click**: opens the panel.
- **Right click**: open panel, refresh or hide.
- Show/hide: *Floating widget* in the tray menu, or the **Vértice widget** shortcut.

### Notifications

All can be turned on or off in **Settings**.

| Alert | When |
|---|---|
| **Limit alerts** (on by default) | When an account's 5-hour or weekly limit passes 80% and 95% (with the projection if there is one), and when that limit resets. Once per window, also across restarts. |
| **Use it or lose it** | When a weekly limit resets in less than 6 h and you used 60% or less. Once per week and account. |
| **Weekly summary** | Monday from 8:00 (or the first time the app opens that week): last week's tokens and estimated cost per tool, the change from the week before and the top project. |

**Notifications with a destination**: clicking an alert while it is on screen opens the panel where it belongs (limits → Home, weekly summary → Activity, sign-in → Accounts). Windows does not tell the app about clicks made later from the Notification Center.

---

## 9. Panel sections

The side menu remembers the last section. The panel is meant for non-technical users:

- each section has a sentence saying what it is for;
- hard terms have a **"?"** that explains them on hover;
- advanced data (cache, table by model, git branches, 📄 instruction files, log) only shows with **Settings › Show technical details**.

| Menu | Contents |
|---|---|
| Home | Each account's limits and the usage of today and the week. |
| Activity | Usage by period, model, hour and project. |
| Accounts | Accounts, sign-ins, plan and times the limit was hit. |
| Projects | Projects and the account each one opens with. |
| Settings | Language, alerts, shortcuts, backup, diagnostics… |

### Home

- **Heavy conversations now** (only when there are some): Claude Code and Codex conversations active in the last 6 h whose last message carried more than 150K tokens of context, with what each new message costs (with cache, and when the cache expired after 5 idle minutes). Time for `/compact` or a new conversation.
- **One card per tool**: the limits of **each account** and their reset, tokens and estimated cost of today and 7 days, and the 14-day chart.
- **Projection**: under a limit, "At this pace you reach 100% in …" when, at the average pace since the window started, it would hit 100% before the reset.

### Activity

Filters: period (**today / 7 / 30 / 90 days**) and **All / No cache**.

- **Totals per tool** with cost and **change** against the previous period of the same length (▲ more, ▼ less).
- **Daily chart** and **table by model**, with cost and **Cache %** (share of the input read from cache, much cheaper; amber when below half).
- **Hours**: day-of-week × hour grid with the period's tokens and the peak slot.
- **By project**: folder where each conversation ran, that folder's account, tokens, Cache %, change (periods up to 30 days) and cost.
- **Conversations**: title (your first request), project, tool, last activity, main model, tokens and total cost.

### Accounts

Your accounts (your normal VS Code one and the ones you create), who is signed in to Claude and Codex, and their limits. Gemini is shown apart and read-only. Under each tool:

- **Plan**: enter what you pay per month and it is compared with what the last 30 days would cost at API prices ("4.1× value"). A project's usage counts for the account that opens it (the normal one if none).
- **Limit hits**: how many times it reached 100% (5 h or weekly) in 30 days, how long it was blocked, and the weekly peak of the last 4 weeks.
  - 3 hits or more → "your plan falls short".
  - No hits and 3 weeks under 50% → "a lower plan might be enough".
- **Sign-in not renewed**: if the sign-in file has not changed for 30 days or more (only its date is checked), it warns that it may ask you to sign in again.

### Projects

Folders and workspaces with the account they open with. For each one:

- tokens and cost of the last 30 days (subfolders included);
- for a git repository: branch, changed files and commits to push (↑) or pull (↓);
- **📄** chip: how many tokens the project's instruction files add to every message and what that adds up to per month with your real calls (at cache-read price). Amber above 10K tokens; details on hover. It counts:
  - `CLAUDE.md` and `CLAUDE.local.md` of the folder and its parents, `.claude/CLAUDE.md`, `.claude/rules/*.md`;
  - the account's `CLAUDE.md` and the automatic memory `MEMORY.md` (first 200 lines);
  - for Codex, the account's and the repository's `AGENTS.md`.

When you press **Open** and the account is not signed in (or may have expired), it says so first and offers **Connect first**. The launcher and the Explorer menu warn the same way.

The **Detected** tab lists folders where you used Claude Code or Codex in the last 30 days that are not in the list, to add them in one click (✕ stops suggesting one).

### Settings

- **Language** (English / Español), start with Windows, widget, theme.
- Limit alerts and weekly summary.
- Explorer menu, Start-menu shortcuts, keyboard shortcuts.
- Cloud backup.
- **System check** ("Check now"): VS Code, Claude Code and Codex installed, PowerShell, data folder, histories, Antigravity, each account's sign-in, start with Windows, Explorer menu, shortcuts and age of the price table, with how to fix what fails.
- **Show technical details**, log and data folder.

---

## 10. Accounts

An account is **a place where Claude Code and Codex keep their own sign-in**:

| Account | Where the sign-in lives |
|---|---|
| **Your normal VS Code** (can be renamed, e.g. "PERSONAL") | `~/.claude` and `~/.codex`, as always. |
| **Each new account** | `%USERPROFILE%\.claude-cuentas\<id>\claude` and/or `...\codex`. |

For each tool of a new account you choose **Own sign-in** or **Share with your normal VS Code** (e.g. its own Claude for work and the same Codex for everything).

### Create an account

1. **+ New account** → name and which tools get their own sign-in.
2. **Connect ↗** → an empty VS Code window opens with that account. Sign in once to Claude Code (and Codex if it is its own) with their normal sign-in.
3. Done: Claude Code and Codex keep and renew that sign-in in its folder. No need to sign in again.

### Remove an account

With **✕**. Its projects move to the normal account. Its sign-in folder **stays on disk** (delete it by hand if you want).

### Notes

- There is no "switch account": each project opens directly with its own, and several can be open at once.
- **Gemini: one account only**, the one signed in to Antigravity.

---

## 11. Projects (folders)

Every folder or workspace you add opens in VS Code with the account you choose.

### Add and manage

- **+ Add folder** / **+ Workspace**: choose the account, then the folder or the `.code-workspace` (you can pick several).
- In each row: change the account, **Open**, or remove it with **✕** (nothing is deleted from disk).
- The list is a **tree**: common parent folders are grouped (e.g. `C:\proyectos` › `cicsa` › sam) and each group folds with a click.

### How it opens

- Always in **your own VS Code** (usual extensions, settings and history), in a new window.
- Only that window gets `CLAUDE_CONFIG_DIR` / `CODEX_HOME` with the account's folder: VS Code passes the command line's environment only to the window it opens.
- If the folder is already open in another window, **Open** brings it to the front or asks whether to reopen it.
- **VS Code profile**: a folder opened before keeps its profile. A new folder, or the sign-in window, gets `--profile` with the profile you use most, so it does not open with the default one (with other extensions, e.g. without Codex).
- `--user-data-dir` is not used: that separate instance does not know your profiles and once deleted from disk extensions only your profile used.

### After restarting VS Code

The windows VS Code restores come back **without** the account's variables. **⟳ Sync windows** (in Projects, or in the tray menu) checks the folders that have an account of their own and closes and reopens only those open without it (`open.ps1 -Reopen`, without asking; it exits with code 10 when it reopened). The [VS Code extension](#12-vs-code-extension) also does it by itself.

### Opening without the panel

Both are turned on the first time and can be turned off in Settings.

- **Explorer menu**: right-click a folder, inside a folder or on a `.code-workspace` → **Open in VS Code with its account**. In Windows 11 it is under "Show more options" (or Shift + right click). For `.code-workspace` files it is also in the short menu: **Open with → VS Code with its account**.
  - A top-level item in the Windows 11 menu would need the app to be an MSIX package, so it is not used.
  - Registry keys: `HKCU\Software\Classes\…\shell\VerticeVSCode` and `HKCU\Software\Classes\Vertice.VSCodeAccount`.
- **Start menu** → folder **VS Code (Vértice)**, with one shortcut per project: type its name in Start and press Enter.

Both run `vertice.exe --open <path>`. A subfolder uses the account of the added folder that contains it; a folder outside the list opens normally. If the app is in the tray it does the work; if not, it starts, launches VS Code and quits.

---

## 12. VS Code extension

**Problem:** a window opened **from inside VS Code** (File › Open Recent, dragging a folder…) inherits the environment of the window it was opened from, so Claude Code and Codex would use the wrong account.

**Solution:** `install.ps1` installs a small extension (`vscode/`), in the default profile and in each of yours, that fixes it by itself, with no clicks:

- It starts before Claude Code and Codex and, if the project belongs to another account, sets that account's `CLAUDE_CONFIG_DIR` / `CODEX_HOME` in the window's extension host and its new terminals.
- If Claude Code or Codex were already running (a restored panel), Vértice reopens the window with its account without asking (`vertice.exe --reopen <path>` → `open.ps1 -Force`).
- Shows the window's account in the **status bar**.
- Command: **Vértice: reopen this project with its account**.
- Follows Vértice's language (or VS Code's when Vértice has none saved).

It only reads Vértice's `folders.json` and `settings.json`. To reinstall it alone:

```powershell
.\vscode\install-extension.ps1
```

---

## 13. Cloud backup of the settings

**Settings → Backup.**

Vértice finds the folders that **OneDrive**, **Google Drive for desktop**, **Dropbox** and **iCloud Drive** sync (or you choose another one) and saves `<folder>\Vertice\vertice-<computer>.json`. The cloud app uploads it.

| | |
|---|---|
| **Contains** | Accounts (name and which tools have their own sign-in), projects with their account, plan prices and alert switches. |
| **Does not contain** | Sign-ins. After restoring, each account with its own sign-in presses "Connect" once. |
| **Automatic backup** | On every change of accounts or projects (checked every 20 s). Also "Back up now". |
| **Restore** | From the backups in that folder (one per computer) or from a file. The previous settings are kept in `folders.json.bak`. |

**Why not with an API key:** Google Drive and OneDrive require an OAuth sign-in and a registered app; Vértice would have to keep that access and call their servers, which is exactly what it does not do. Their desktop apps already do that job.

---

## 14. Where the data comes from

| | Tokens used | Limits | Who is signed in |
|---|---|---|---|
| **Claude** | `~/.claude/projects/**/*.jsonl` (and those of each `~/.claude-cuentas/*/claude`) | `cachedUsageUtilization` that Claude Code writes in its `.claude.json` | `oauthAccount` in that same `.claude.json` |
| **Codex** | `~/.codex/sessions` and `archived_sessions` (also in `~/.claude-cuentas/*/codex`) | `rate_limits` that Codex writes in those sessions | email and plan in `auth.json` (read to show them; never stored) |
| **Gemini** | Antigravity's SQLite conversation databases | Antigravity's local server (`GetUserStatus`), only with Antigravity open | the same |

Keep in mind:

- **Limits are the last ones the tool left**: they update every time you use it with that account. If the reading is old, the panel says "read … ago"; after the reset time it shows 0%.
- **Gemini, approximate figures**: Antigravity stores usage in an undocumented internal format. The counters of each call are read; the date comes from the conversation's steps. Gemini does not record the project.
- **"All" vs "No cache"**: "All" adds input + output + cache; "No cache" only input and output. Cache reads are most of the volume and cost much less.
- **By project**: Claude Code writes the folder (`cwd`) on every history line and Codex in `session_meta`. The last 90 days are kept.
- **Unknown format**: if a tool changes how it writes its history or limits, the card says so instead of showing 0, until it is understood again.

**Refresh rate:** Claude/Codex files every 20 s (windows are only redrawn when something changed), history every 2 min, Gemini quota every 3 min.

---

## 15. Estimated cost

The price table is `src-tauri/prices.json` (embedded in the app; the weekly summary uses it through `src-tauri/src/pricing.rs` and the panel gets it inside the state, see `ui/src/lib/pricing.ts`): API list price in USD per million tokens (input, output, cache read and cache write) per model, as of 2026-12-15.

> It is what those tokens would cost **through the API**. With a subscription (Max, Plus, Pro…) you do not pay per token: it is a reference to compare.

- **Claude**: Anthropic's model table; cache write = 1.25 × input.
- **Codex (GPT-6.x) and Gemini**: OpenAI's and Google's price pages; they do not charge for cache writes.
- Models without a public price (e.g. `codex-auto-review`, `gemini-pro-default`) show "—" and do not add up. A `*` next to a cost means some tokens have no price.
- ⚠️ **Gemini 3.x Flash doubles its price on 2027-01-01**: update the table then.

---

## 16. Files the app keeps

Data folder: `%APPDATA%\com.faro.ai-tokens\`

| File | Contents |
|---|---|
| `settings.json` | Interface language. |
| `folders.json` | Accounts (name, which tools have their own sign-in, plan price) and projects. |
| `usage-cache.json` | Incremental history cache. If you delete it, it is rebuilt. |
| `widget.json` | Widget position and state. |
| `alerts.json` | Whether alerts and the weekly summary are on, and which were already shown. |
| `backup.json` | Cloud backup folder and whether it is automatic. |
| `limit-hits.json` | Times each limit reached 100% and the weekly peak (90 days). |
| `recent.json` | Last projects opened (tray menu). |
| `windows.json` | Which account each VS Code window was opened with (written by `open.ps1`). |
| `vertice.log` | Log (past 1 MB it becomes `vertice.log.1`). |
| `open.ps1` | Copy of the launcher embedded in the `.exe`. |

Files from before 2.1 (`avisos.json`, `topes.json`, `recientes.json`, `respaldo.json`, `ventanas.json`, `folders.json.antes`) are renamed by themselves on the first start.

Other paths:

| Path | What it is |
|---|---|
| `%LOCALAPPDATA%\Programs\Vertice\vertice.exe` | The installed app. |
| `%LOCALAPPDATA%\com.faro.ai-tokens\` | Embedded browser (WebView2) data. |
| `%USERPROFILE%\.claude-cuentas\` | Sign-ins of the new accounts (they belong to Claude Code and Codex, not to Vértice). |

---

## 17. Code layout

```
vertice-myaa/
├─ install.ps1             builds, installs, creates shortcuts, installs the extension
├─ uninstall.ps1           removes everything (with -DeleteData, also the settings)
├─ package.json            Node tooling: Vite, TypeScript, ESLint, Prettier, Vitest, Tauri CLI
├─ vite.config.ts          one entry per window; build → dist/ (embedded in the .exe)
├─ tsconfig.json           strict TypeScript for ui/src
├─ eslint.config.js        typed ESLint rules
├─ .github/workflows/      CI: pages and app checks
├─ ui/                     the three windows
│  ├─ index.html           panel        ┐ static texts are data-i18n keys
│  ├─ widget.html          widget       │ filled from the catalogs
│  ├─ launcher.html        launcher     ┘ (Ctrl+Alt+P)
│  ├─ styles/, *.css       tokens, layout, components and views
│  └─ src/
│     ├─ bindings.ts       GENERATED: typed commands, events and types of the backend
│     ├─ lib/
│     │  ├─ api.ts         bindings + folderCall (errors as { ok: false, error })
│     │  ├─ i18n.ts        current language, t (texts), apply() for data-i18n
│     │  ├─ i18n/en.ts     English texts   ┐ same shape,
│     │  ├─ i18n/es.ts     Spanish texts   ┘ checked by the compiler
│     │  ├─ format.ts      numbers, dates, durations by language; esc()
│     │  ├─ usage.ts       token sums of the history
│     │  ├─ pricing.ts     estimated cost
│     │  ├─ picker.ts      custom pickers (also inside dialogs)
│     │  └─ fuzzy.ts       launcher search
│     ├─ panel/
│     │  ├─ main.ts        navigation, events, dialogs, backend wiring
│     │  ├─ state.ts       page state and shared HTML helpers
│     │  ├─ charts.ts      SVG charts and heatmap
│     │  └─ views/         summary, usage, accounts, folders, settings
│     ├─ widget/main.ts    floating widget
│     ├─ launcher/main.ts  project launcher
│     └─ **/*.test.ts      Vitest tests
├─ src-tauri/
│  ├─ open.ps1             opens VS Code with an account (embedded in the .exe)
│  ├─ prices.json          price table (embedded in the .exe)
│  ├─ tauri.conf.json      Tauri configuration (dev server, dist/, CSP)
│  └─ src/
│     ├─ main.rs, lib.rs   startup: plugins, tray, shortcuts, arguments, poller; tauri-specta builder
│     ├─ engine.rs         shared state (AppState) and refreshes; the "state" event
│     ├─ commands.rs       commands the pages call (slow work off the main thread)
│     ├─ i18n.rs           interface language for the Rust side
│     ├─ accounts.rs       who is signed in and Claude/Codex limits
│     ├─ providers/        limit types and Gemini quota (Antigravity's local server)
│     ├─ usage.rs          incremental readers of the three histories (+ protobuf/SQLite)
│     ├─ folders.rs        accounts, projects → account, git status
│     ├─ shell.rs          Explorer menu and Start-menu shortcuts (--open)
│     ├─ ui.rs, tray.rs    windows (on-demand panel, widget, launcher), tray and icon; the "goto" event
│     ├─ notify.rs         limit alerts, "use it or lose it" and weekly summary
│     ├─ pricing.rs        estimated cost (reads prices.json)
│     ├─ backup.rs         settings backup to a cloud folder
│     ├─ limits.rs         history of limit hits and weekly peaks
│     ├─ diag.rs           system check in Settings
│     ├─ win.rs            the only unsafe code: processes and Windows registry
│     └─ autostart.rs, paths.rs, util.rs
└─ vscode/                 VS Code extension (extension.js, package.nls*.json, install-extension.ps1)
```

---

## 18. Languages (i18n)

Everything in the code, scripts, file names and logs is in English. The **interface** (panel, widget, launcher, tray menu, notifications, dialogs, the VS Code extension) is in **English and Spanish**.

- The choice is saved by the backend in `settings.json`, so the tray and the notifications follow it too. With no choice saved, the Windows display language decides.
- **Rust**: `i18n::tr("English", "Español")`, or `if i18n::es() { … } else { … }` for texts with arguments.
- **Pages**: one catalog per language, `ui/src/lib/i18n/en.ts` and `es.ts`. `es.ts` is typed as `Messages` (the shape of `en.ts`), so a missing or extra text, or a function with other arguments, does not compile. Scripts read `t.section.text` (or call `t.section.text(n)` for texts with values); the HTML marks elements with `data-i18n="section.text"` (inner HTML) or `data-i18n-title` / `data-i18n-aria-label` / `data-i18n-help` / `data-i18n-placeholder`. A test checks that every key in the HTML exists in both catalogs.
- **PowerShell launcher**: receives `-Lang en|es` for its dialogs.
- **VS Code extension**: `package.nls.json` / `package.nls.es.json` for its manifest, `L()` in `extension.js`.

Adding a language on the pages: copy `es.ts`, translate it, and add it to `CATALOGS` in `ui/src/lib/i18n.ts` (the Rust side, the launcher and the extension still use English/Spanish pairs).

---

## 19. Performance

Measured on this computer (private memory, every process of the app):

| | Electron (before) | Tauri (now) |
|---|---|---|
| Widget only (panel closed) | ~280 MB | ~105–115 MB |
| Panel + widget | ~280 MB | ~145 MB |
| Install size | ~370 MB (`node_modules`) | 5.4 MB (one `.exe`) |

How:

- the engine is Rust (13 MB against 80 MB for Electron's main process);
- the panel only exists while it is open;
- WebView2 runs without GPU (two static pages do not need it);
- the only HTTP request (to Antigravity, on your computer) uses the Windows TLS stack.

---

## 20. Troubleshooting

**First:** Settings › System and privacy › **Check now**. It checks everything needed and says how to fix what fails.

| Symptom | What to do |
|---|---|
| A project opened with the wrong account (e.g. after restarting VS Code) | **⟳ Sync windows** in Projects or in the tray menu. |
| Limits do not change | They are the last ones the tool left: they update when you use it with that account. Check "read … ago". |
| Gemini has no limits | Open Antigravity: its limits are only read while it is open. |
| A card says "unrecognized format" | The tool changed its format; the reader in `usage.rs` / `accounts.rs` needs an update. |
| Ctrl+Alt+U or Ctrl+Alt+P do nothing | Another program owns that shortcut. The app still works from the tray. |
| An account asks to sign in again | **Connect ↗** in Accounts. |
| Totals look wrong | Delete `usage-cache.json` in the data folder; it is rebuilt. |
| The interface is in the wrong language | Settings › General and alerts › Language. |

**Log:** `vertice.log` in the data folder (startup, errors reading histories or Antigravity, failed VS Code launches, reopenings, backups, restores and alerts). In Settings: **View log** and **Open data folder**.

---

## 21. Notable changes

- **2.1.0 — TypeScript pages and a typed contract**: the pages are strict TypeScript ES modules built with Vite (no more global `window.*` objects); the commands, events and every type they exchange are generated from Rust with tauri-specta; texts live in typed per-language catalogs; ESLint, Prettier, Vitest, clippy, rustfmt and a GitHub Actions workflow check every change. Building needs Node.js.
- **2.1.0 — English code base and bilingual interface**: code, comments, scripts (`install.ps1`, `uninstall.ps1`, `open.ps1`, `install-extension.ps1`), data files and logs in English; interface in English and Spanish with a selector in Settings. Data files and registry keys from earlier versions are migrated on the first start.
- **It used to be called "AI Tokens"** and was built with Electron. The installer removes its shortcuts and folder; the data stays in `%APPDATA%\com.faro.ai-tokens\`.
- **2026-12-15 — no copies of sign-ins**: earlier versions kept copies of sign-ins to switch accounts. Not anymore; those copies (`accounts.dat` and the Codex ones inside `.claude-cuentas`) were deleted. Now each project opens with its account.
- **2026-12-15 — no `--user-data-dir`**: that separate VS Code instance deleted extensions only the user's profile used. They were reinstalled with `code --profile <profile> --install-extension`, and Vértice now always uses the same VS Code.
