# Vértice

**English** · [Español](README.es.md)

Vértice is a Windows tray app for people who code with AI. It keeps **several Claude Code and Codex accounts active at the same time**, opens each project with its own, shows how much of each limit is left, and has a **chat that answers about your projects and acts on them with your permission**. It also reads the usage of the **Gemini account in Antigravity**.

![Vértice home: the limits of each account and the activity of the last 14 days](docs/images/en/home.png)

*All the screenshots use invented accounts, projects and data.*

**Contents:** [Accounts](#several-accounts-at-the-same-time) · [Projects](#each-project-with-its-account) · [Limits and usage](#limits-usage-and-cost) · [Agents](#see-what-your-agents-do) · [Chat](#a-chat-that-knows-your-projects) · [Notes and reminders](#notes-and-reminders) · [Widget](#everything-at-a-glance) · [Privacy](#privacy) · [Install](#install)

## Key features

### Several accounts at the same time

Keep your work and personal sign-ins open in different windows, without signing in again when you go from one project to another. For each account you choose whether Claude Code and Codex have their own sign-in or share your usual one.

It works with an **API key** too: there are no plan limits then, so it shows what you spend. And it warns you if a key is being charged instead of the plan you pay for.

It also compares what you pay each month with what that usage would cost through the API, and tells you how often you ran into a limit.

![Accounts: plan, limits and value of each one](docs/images/en/accounts.png)

### Each project with its account

Assign an account to each folder or workspace and open it with one click, in VS Code or in a terminal. Group your projects by category, mark your favorites, or add the ones Vértice detects from your activity.

![Projects with their category, usage and account](docs/images/en/projects.png)

From any window, **Ctrl+Alt+P** opens the launcher. You can also open a project from the widget or by right-clicking its folder in File Explorer.

<p align="center"><img src="docs/images/en/launcher.png" alt="Launcher to find a project and open it with its account" width="560"></p>

### Limits, usage and cost

- **Limits** of 5 hours and of the week for each Claude Code and Codex account, with the time left until they reset and, at your current pace, when you would run out.
- **Usage history** by day, project, conversation, model and hour, with the estimated cost at API prices.
- **Alerts** when you get close to a limit, when a conversation carries too much context, or when a sign-in may need renewing.

![Activity: daily usage by tool](docs/images/en/activity.png)

### See what your agents do

A live graph of the conversations of Claude Code, Codex and Antigravity: which one gave a task to which, what each one is doing and what it answered. Click a circle to read it step by step.

![Agents: a Claude Code conversation that gave tasks to Codex, Antigravity and its own sub-agents](docs/images/en/agents.png)

Windows also notifies you when Claude Code or Codex finish a long job, ask you something or wait for your permission.

### A chat that knows your projects

Write whatever you need and choose who answers: Claude Code, Codex or Gemini. Ask what was left halfway, what you did this week or which program has a port open.

It can also run commands and change files. You decide how far it goes, from **Read only** to **Automatic**. When it asks for permission, it says in plain words what it is for, and you can see the exact command before allowing it.

| Ask about your projects | Allow each action |
| --- | --- |
| ![Chat that says what was left halfway and files a note](docs/images/en/chat.png) | ![Card that explains a command and asks for permission](docs/images/en/chat-permission.png) |

### Notes and reminders

Tell the chat what you want to remember and it files it in its place, in your Obsidian vault or in any folder you choose. You can undo it, and you can read and edit your notes right there.

Ask it to remind you of something, or to check something by itself every Friday. You can also dictate or drop a recording: the audio is turned into text on your computer.

| Your notes, by folder | Reminders and planned tasks |
| --- | --- |
| ![List of notes: the latest ones and the folders](docs/images/en/chat-notes.png) | ![Reminders and tasks planned from the chat](docs/images/en/chat-reminders.png) |

**Ctrl+Alt+J** opens a line to write something down without leaving what you are doing:

<p align="center"><img src="docs/images/en/quick-note.png" alt="Quick note" width="560"></p>

### Everything at a glance

The floating widget shows your limits, when they reset and how your usage is going. From it you open your projects and the chat, and you choose what it shows.

<p align="center"><img src="docs/images/en/widget-projects.png" alt="Widget with the limits and the projects" width="700"></p>

### And also

- English and Spanish, with a light and a dark theme.
- Backup of your settings in OneDrive, Google Drive, Dropbox or iCloud, without sign-ins.
- A VS Code extension that shows the account of each window and corrects it if it is not the right one.
- A start guide and a system check that say what is missing and how to get it.
- A notice when there is a new version.

## Privacy

- Vértice **never asks for, copies or stores passwords, keys or sign-ins**: you sign in inside Claude Code or Codex. From the sign-in file of Codex it only takes your email and plan, to show them.
- Limits, usage and the Agents view are read from the files those tools write on your computer.
- The chat uses the tools you already have. Your message, and what is needed to answer it, goes to the provider of the agent you choose, and counts against your account's limits.
- Once a day it looks on GitHub for a new version. It sends nothing about you, and you can turn it off.

Details in [Data and privacy](docs/en/data-and-privacy.md).

## Install

You need Windows 10 or 11, VS Code, and Claude Code or Codex. Antigravity is optional.

1. Download **`vertice.exe`** from the [latest version](https://github.com/asanchezx96/vertice-myaa/releases/latest).
2. Open it. It installs itself for your user, without administrator rights.
3. Follow the start guide: it says what is missing on your computer and helps you connect an account and add a project.

> [!NOTE]
> The file is not signed, so Windows may say "Windows protected your PC": choose **More info › Run anyway**. GitHub builds each version from this code and scans it with Microsoft Defender, and its page has the SHA-256 to [check your download](docs/en/getting-started.md#check-the-download).

[Getting started](docs/en/getting-started.md) explains it step by step.

### Build it yourself

You need Node.js 20 or later, Rust (MSVC) and the Visual Studio Build Tools. In PowerShell:

```powershell
git clone https://github.com/asanchezx96/vertice-myaa.git
cd vertice-myaa
.\install.ps1
```

## Documentation

[Getting started](docs/en/getting-started.md) · [User guide](docs/en/user-guide.md) · [Data and privacy](docs/en/data-and-privacy.md) · [Troubleshooting](docs/en/troubleshooting.md) · [Development](docs/en/development.md)

## License

You can use, change and share Vértice for free, also at work, but not sell it or a service based mainly on it: [Apache License 2.0 with the Commons Clause](LICENSE).
