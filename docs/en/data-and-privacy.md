# Data and privacy

[Vértice](../../README.md) · [Documentation](README.md) · [Español](../es/data-and-privacy.md)

## Privacy: what it does and does not do

**It never asks for, copies or stores passwords, keys or sign-ins.** From the sign-in file of Codex (`auth.json`) it only takes the email, the plan and whether there is an API key, to show them; the one of Claude is never opened.

- Each account signs in **inside Claude Code or Codex**, with their own flow, and the tool keeps the sign-in.
- Vértice only **reads** what those tools write to show themselves: who is signed in, the limits and the usage history.
- **It calls no server** of Anthropic, OpenAI or Google. It only makes two requests of its own: to Antigravity, on your own computer, and to GitHub, for new versions.
- **New versions**: once a day it asks GitHub which is the latest version of Vértice (`api.github.com/repos/asanchezx96/vertice-myaa/releases/latest`). It sends nothing about you, your accounts or your projects; GitHub sees your IP address, as when you open any of its pages. It downloads and installs nothing. It is turned off in **Settings › System and privacy**.
- The **chat** runs Claude Code, Codex or Antigravity as they are installed, with the sign-in they already have: it is the tool that sends your message, and what it reads from your projects, to its provider, just as when you use it in a terminal. It only runs when you send a message and at the time of what you have planned.
- **Each message goes with what is needed to understand it**: the last messages, the answer you have pinned to the top, the names and folders of your projects, the list of your notes and the text of the ones that have to do with it, and what the computer is like (processor, memory and graphics card). If you name a project, also the list of its files and its latest commits; if you ask about the agents, what they are doing in all your projects; if you ask what was left halfway, the git status of each one; if you ask what you did, your commits of those days and what you asked the agents for, in short; and if you ask about the computer (a port, Docker, who used a program), the programs that have ports open with their folder and command, the containers and the commands of your agents that used it, of all your projects. Your agenda goes too: the reminders and the planned tasks. **All of that reaches the provider of the agent you chose**; in the notes, in what you asked the agents for and in the commands, values that look like passwords or keys are masked first, though one written in an unusual way may not be recognized. With a company or group chosen at the top, only its projects, its notes and the ones loose in the main folder go, except what you ask about the computer. Without a folder of notes chosen, none are sent. Opening or editing a note in the window sends nothing.
- **What the agent can do from the chat is up to you**, with the mode, and that does not depend on the model obeying but on the permissions of each tool:
  - In **Read only** it cannot write files: Claude Code runs with `--restricted` and only its reading and searching tools; Codex, in its read-only sandbox; Antigravity, with rules that deny writing and running commands. Answering the questions at the end, filing a recording and planned tasks always go this way.
  - In **Ask** and **Accept edits**, the tool stops and waits for your answer. Claude Code still runs with `--restricted`, so it does not use the permissions given in your own settings; Codex stays in its read-only sandbox and only leaves it with what you allow; Antigravity, which may be allowed to edit without asking, is made to ask with a hook in the folder of the chat, without touching your settings, and if it still does something without asking, Vértice stops the answer and tells you.
  - In **Automatic** the tool decides by its own judgement: the automatic mode of Claude Code and the one of Antigravity, and Codex's automatic reviewer.
  - What a command you allowed does **cannot be undone from Vértice**, and what its output shows reaches the provider of the agent, like any file it reads.
- The **notes** are not written by the agent: it answers with a list of changes; Vértice checks them, only writes inside the folder you chose and can undo them.
- The conversation and what is needed to undo are kept in `chat.json`, in the data folder, and **are not part of the cloud backup**. Claude Code and Codex are told not to keep theirs; Antigravity keeps its own history.
- The **images** you paste in the chat are kept in `chat-images`, in the data folder, and are sent to the provider of the agent you chose, which can also look again at the ones of the last messages. They are deleted when the conversation is cleared and are not part of the cloud backup.
- **Recordings** are transcribed on the computer and the audio is not sent anywhere; the text that comes out of them is sent to the agent to be filed. What transcribes them ([faster-whisper](https://github.com/SYSTRAN/faster-whisper)) is only installed if you ask for it, in **Settings › Chat**: it is downloaded from PyPI and Hugging Face to `%LOCALAPPDATA%\com.faro.ai-tokens\speech` and removed from the same place. If Python is missing, it is installed with winget.
- What you **dictate** is transcribed on the computer with that same program; the audio goes through a temporary file that is deleted as soon as it ends. The microphone is only used while you dictate.
- **Reminders** and planned tasks are kept in `agenda.json`, in the data folder, and are not part of the cloud backup.
- For the **alerts about agents**, Vértice reads in the background the end of the recent conversations of Claude Code and Codex: it only looks at whether the turn ended or waits for something, stores and sends nothing, and is turned off in **Settings**.
- For the **alerts about projects** it uses `git` in the folders you added, without changing anything. If you have just pushed something to GitHub and its program `gh` is installed, it asks it about the checks of that commit: it is `gh` that connects, with the sign-in it already has, and Vértice does not see it. It is turned off in **Settings** too.
- To know whether a Claude account is signed in, it only checks that `.credentials.json` exists; **it never opens it**.
- **API keys**: Vértice only looks at whether there is one, in the Windows variables, in the account's `settings.json` or in Codex's `auth.json`. It does not keep it, show it or put it in the backup. If something points to a key, or there is no plan, it asks Claude Code itself how it is signed in (`claude auth status`). **I have an API key** opens the `settings.json` of that account in Notepad: you write the key there and Claude Code takes it from that file.
- The cloud backup **contains no sign-ins**.
- The **Agents** section shows the **content of the conversations** (what was asked, the answers, the commands and their output, the images). It reads it from the histories on the computer **only while that section is open** (besides the alerts and what you ask in the chat, explained above), keeps it in memory to draw it and drops it when closed: **it is not stored, not sent anywhere and not part of the cloud backup**. It opens no credentials and does not connect to the tools: it reads the same files the usage already comes from.

**Why:** Anthropic's terms say other applications may not "collect, store or broker" Claude.ai credentials or tokens. For Gemini, Google's terms forbid switching accounts to extend limits, so only one is supported.

## Cloud backup of the settings

**Settings → Backup.**

Vértice finds the folders that **OneDrive**, **Google Drive for desktop**, **Dropbox** and **iCloud Drive** sync (or you choose another one) and saves `<folder>\Vertice\vertice-<computer>.json`. The cloud app uploads it.

| | |
|---|---|
| **Contains** | Accounts (name and which tools have their own sign-in), projects with their account, plan prices and alert switches. |
| **Does not contain** | Sign-ins. After restoring, each account with its own sign-in presses "Connect" once. |
| **Automatic backup** | On every change of accounts or projects (checked every 20 s). Also "Back up now". |
| **Restore** | From the backups in that folder (one per computer) or from a file. The previous settings are kept in `folders.json.bak`. |

**Why not with an API key:** Google Drive and OneDrive require an OAuth sign-in and a registered app; Vértice would have to keep that access and call their servers, which is exactly what it does not do. Their desktop apps already do that job.

## Where the data comes from

| | Tokens used | Limits | Who is signed in |
|---|---|---|---|
| **Claude** | `~/.claude/projects/**/*.jsonl` (and those of each `~/.claude-cuentas/*/claude`) | `cachedUsageUtilization` that Claude Code writes in its `.claude.json` | `oauthAccount` in that same `.claude.json` |
| **Codex** | `~/.codex/sessions` and `archived_sessions` (also in `~/.claude-cuentas/*/codex`) | `rate_limits` that Codex writes in those sessions | email and plan in `auth.json` (read to show them; never stored) |
| **Gemini** | Antigravity's SQLite conversation databases | Antigravity's local server (`GetUserStatus`), only with Antigravity open | the same |

The **Agents** section also reads, from those same histories, the text of every step:

| | Conversation |
|---|---|
| **Claude Code** | `~/.claude/projects/<project>/<session>.jsonl` (and those of each account) |
| **Codex** | `~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl` (and those of each account) |
| **Antigravity** | `~/.gemini/antigravity/brain/<id>/.system_generated/logs/transcript.jsonl` and the same under `antigravity-cli` |

Only conversations active in the chosen period (up to 24 h) and, of each, the most recent part; reasoning the tool stores encrypted or does not store is not shown.

Keep in mind:

- **Limits are the last ones the tool left**: they update every time you use it with that account. If the reading is old, the panel says "read … ago"; after the reset time it shows 0%.
- **Gemini, approximate figures**: Antigravity stores usage in an undocumented internal format. The counters of each call are read; the date comes from the conversation's steps. Gemini does not record the project.
- **"All" vs "No cache"**: "All" adds input + output + cache; "No cache" only input and output. Cache reads are most of the volume and cost much less.
- **By project**: Claude Code writes the folder (`cwd`) on every history line and Codex in `session_meta`. The last 90 days are kept.
- **Unknown format**: if a tool changes how it writes its history or limits, the card says so instead of showing 0, until it is understood again.

**Refresh rate:** Claude/Codex files every 20 s (windows are only redrawn when something changed), history every 2 min, Gemini quota every 3 min.

## Estimated cost

The price table is `src-tauri/prices.json` (embedded in the app; the weekly summary uses it through `src-tauri/src/pricing.rs` and the panel gets it inside the state, see `ui/src/lib/pricing.ts`): API list price in USD per million tokens (input, output, cache read and cache write) per model, as of 2026-12-15.

> It is what those tokens would cost **through the API**. With a subscription (Max, Plus, Pro…) you do not pay per token: it is a reference to compare.

- **Claude**: Anthropic's model table; cache write = 1.25 × input.
- **Codex (GPT-6.x) and Gemini**: OpenAI's and Google's price pages; they do not charge for cache writes.
- Models without a public price (e.g. `codex-auto-review`, `gemini-pro-default`) show "—" and do not add up. A `*` next to a cost means some tokens have no price.
- ⚠️ **Gemini 3.x Flash doubles its price on 2027-01-01**: update the table then.

## Files the app keeps

Data folder: `%APPDATA%\com.faro.ai-tokens\`

| File | Contents |
|---|---|
| `settings.json` | Interface language. |
| `folders.json` | Accounts (name, which tools have their own sign-in, plan price) and projects. |
| `usage-cache.json` | Incremental history cache. If you delete it, it is rebuilt. |
| `chat.json`, `chat-images\` | The conversation of the chat and its images. |
| `agenda.json` | Reminders and planned tasks. |
| `watch.json` | Which projects left halfway and GitHub checks were already told. |
| `chat-usage.json` | Tokens spent in the chat, by day and model. It cannot be rebuilt: if you delete it, that total starts from zero. |
| `widget.json` | Widget position and state. |
| `alerts.json` | Which alerts are on, and which were already shown. |
| `updates.json` | When it last looked for a new version, which one there is and whether that is turned off. |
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
