# Development

[Vértice](../../README.md) · [Documentation](README.md) · [Español](../es/development.md)

## Run during development

```powershell
npm run tauri dev                  # Vite dev server + the app; pages reload on save
npm run tauri dev -- -- --widget   # widget only
```

## Tests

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

GitHub Actions (`.github/workflows/ci.yml`) runs all of them on every push to `main` and on pull requests, checks that `ui/src/bindings.ts` is up to date, builds the release and scans it with Microsoft Defender.

## Publish a version

1. Put the new number in `package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`, and update both lock files (`npm install --package-lock-only`, `cargo check`).
2. Write `docs/releases/<version>.md`: what is new, in English and Spanish. It becomes the text of the release.
3. `npm run release:check` says whether something is missing. CI runs it too.
4. With all of that in `main` and CI green, push the tag:

```powershell
git tag v2.3.0
git push origin v2.3.0
```

GitHub Actions checks the tag, builds the `.exe`, scans it and publishes the release with its SHA-256. From then on, every Vértice from 2.3.0 tells its user within a day.

## The page ↔ Rust contract

The pages call the backend only through `ui/src/bindings.ts`, **generated** from the Rust commands and types with [tauri-specta](https://github.com/specta-rs/tauri-specta). Every type the pages receive (`AppState`, `View`, `BackupView`, `DiagItem`…) is a Rust struct deriving `specta::Type`, so a change on one side that the other does not follow fails to compile.

After changing a command or one of those structs:

```powershell
npm run bindings     # = cargo test export_bindings: rewrites ui/src/bindings.ts
```

## Code layout

```
vertice-myaa/
├─ install.ps1             builds and runs setup.ps1
├─ setup.ps1               installs a built vertice.exe: copy, shortcuts, Installed apps, extension (embedded in the .exe)
├─ uninstall.ps1           removes everything (with -DeleteData, also the settings)
├─ package.json            Node tooling: Vite, TypeScript, ESLint, Prettier, Vitest, Tauri CLI
├─ vite.config.ts          one entry per window; build → dist/ (embedded in the .exe)
├─ tsconfig.json           strict TypeScript for ui/src
├─ eslint.config.js        typed ESLint rules
├─ .github/workflows/      CI: pages and app checks, and publishing on a tag
├─ scripts/release.mjs     checks that a version is ready to publish
├─ docs/releases/          notes of each version
├─ ui/                     the five windows
│  ├─ index.html           panel        ┐ static texts are data-i18n keys
│  ├─ widget.html          widget       │ filled from the catalogs
│  ├─ launcher.html        launcher     │ (Ctrl+Alt+P)
│  ├─ chat.html            chat         │ (the widget's 💬 button)
│  ├─ quick.html           quick note   ┘ (Ctrl+Alt+J)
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
│     │  ├─ agents.ts      data and graph of the Agents view
│     │  ├─ chatPrefs.ts   agent, account and model that answer in the chat, which company or group it is about and in which mode
│     │  ├─ markdown.ts    the answers' Markdown to safe HTML
│     │  └─ fuzzy.ts       launcher search
│     ├─ panel/
│     │  ├─ main.ts        navigation, events, dialogs, backend wiring
│     │  ├─ state.ts       page state and shared HTML helpers
│     │  ├─ charts.ts      SVG charts and heatmap
│     │  └─ views/         summary, usage, agents, accounts, folders, alerts, settings, chat (Settings › Chat)
│     ├─ widget/main.ts    floating widget
│     ├─ launcher/main.ts  project launcher
│     ├─ quick/main.ts     quick note: a line that is sent to the chat
│     ├─ chat/             chat window (main.ts), its conversation (conversation.ts), pasted images (images.ts), the bar under the pinned answer (split.ts), the notes in it (notes.ts) and their list (noteList.ts), what is planned (agenda.ts) and dictation (voice.ts)
│     └─ **/*.test.ts      Vitest tests
├─ src-tauri/
│  ├─ open.ps1             opens VS Code with an account (embedded in the .exe)
│  ├─ prices.json          price table (embedded in the .exe)
│  ├─ speech.py            transcribes a recording with faster-whisper (embedded in the .exe)
│  ├─ tauri.conf.json      Tauri configuration (dev server, dist/, CSP)
│  └─ src/
│     ├─ main.rs, lib.rs   startup: plugins, tray, shortcuts, arguments, poller; tauri-specta builder
│     ├─ engine.rs         shared state (AppState) and refreshes; the "state" event
│     ├─ commands.rs       commands the pages call (slow work off the main thread)
│     ├─ i18n.rs           interface language for the Rust side
│     ├─ accounts.rs       who is signed in and Claude/Codex limits
│     ├─ signin.rs         who pays: a plan, an API key or a cloud provider
│     ├─ providers/        limit types and Gemini quota (Antigravity's local server)
│     ├─ usage.rs          incremental readers of the three histories (+ protobuf/SQLite)
│     ├─ agents.rs         Agents view: reads the conversations live, only while it is open
│     ├─ chat.rs           the conversation of the chat: queue, what is sent to the agent, doubts and undo; the "chat" and "chat-live" events
│     ├─ cli.rs            runs Claude Code, Codex or Antigravity and follows the answer
│     ├─ permit.rs         what the agent may do (the modes), how what it asks for is shown and what it is told
│     ├─ rpc.rs            the conversation with Codex (app-server) and Antigravity (acp) when they can act
│     ├─ context.rs        what the chat tells the agent beforehand: map of the project you name and running agents
│     ├─ agenda.rs         reminders and planned tasks: what the agent asks for, when each goes off and what is still to be done (agenda.json)
│     ├─ activity.rs       what the user did between two days: commits, what they asked the agents for and estimated time
│     ├─ repos.rs          changes not committed or not pushed, and GitHub checks of what was just pushed (gh)
│     ├─ machine.rs        what the computer tells the chat: open ports and whose they are, Docker, and who has used a program
│     ├─ turns.rs          when an agent ends or waits for the user, from the end of its histories
│     ├─ watch.rs          the thread that looks at all that every 5 s and tells the user
│     ├─ pinned.rs         the answer that stays pinned: its lines and what is said of each one
│     ├─ filing.rs         making, recording and undoing the changes to the notes that the agent asks for
│     ├─ notebook.rs       the folder of the notes: reading it, choosing what to send and changing a file
│     ├─ speech.rs         recordings to text: what suits the computer, installing it and using it
│     ├─ folders.rs        accounts, projects → account, git status
│     ├─ shell.rs          Explorer menu and Start-menu shortcuts (--open)
│     ├─ ui.rs, tray.rs    windows (panel, launcher, chat and quick note on demand, widget), tray and icon; the "goto" event
│     ├─ notify.rs         limit alerts, "use it or lose it", weekly summary and reminders with buttons
│     ├─ pricing.rs        estimated cost (reads prices.json)
│     ├─ backup.rs         settings backup to a cloud folder
│     ├─ limits.rs         history of limit hits and weekly peaks
│     ├─ diag.rs           system check in Settings
│     ├─ update.rs         notice of new versions (GitHub releases)
│     ├─ setup.rs          the .exe installs itself (setup.ps1); state and install of the VS Code extension
│     ├─ win.rs            the only unsafe code: processes, open ports and Windows registry
│     └─ autostart.rs, paths.rs, util.rs
└─ vscode/                 VS Code extension (extension.js, package.nls*.json, install-extension.ps1)
```

## Languages (i18n)

Everything in the code, scripts, file names and logs is in English. The **interface** (panel, widget, launcher, tray menu, notifications, dialogs, the VS Code extension) is in **English and Spanish**.

- The choice is saved by the backend in `settings.json`, so the tray and the notifications follow it too. With no choice saved, the Windows display language decides.
- **Rust**: `i18n::tr("English", "Español")`, or `if i18n::es() { … } else { … }` for texts with arguments.
- **Pages**: one catalog per language, `ui/src/lib/i18n/en.ts` and `es.ts`. `es.ts` is typed as `Messages` (the shape of `en.ts`), so a missing or extra text, or a function with other arguments, does not compile. Scripts read `t.section.text` (or call `t.section.text(n)` for texts with values); the HTML marks elements with `data-i18n="section.text"` (inner HTML) or `data-i18n-title` / `data-i18n-aria-label` / `data-i18n-help` / `data-i18n-placeholder`. A test checks that every key in the HTML exists in both catalogs.
- **PowerShell launcher**: receives `-Lang en|es` for its dialogs.
- **VS Code extension**: `package.nls.json` / `package.nls.es.json` for its manifest, `L()` in `extension.js`.

Adding a language on the pages: copy `es.ts`, translate it, and add it to `CATALOGS` in `ui/src/lib/i18n.ts` (the Rust side, the launcher and the extension still use English/Spanish pairs).

## Performance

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
- the two HTTP requests (to Antigravity, on your computer, and to GitHub, once a day) use the Windows TLS stack.
