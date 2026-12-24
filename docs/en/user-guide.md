# User guide

[Vértice](../../README.md) · [Documentation](README.md) · [Español](../es/user-guide.md)

## What it is

**Vértice** is a Windows tray app for managing accounts and projects and tracking your use of AI coding tools.

- **Accounts and sessions.** Use multiple Claude Code and Codex accounts at the same time. Keep separate sessions for work and personal projects.
- **Projects and workspaces.** Assign an account to each project and open it in VS Code or a terminal with that session. The VS Code extension shows the account each window uses.
- **Usage, quotas, and costs.** Review token history, estimated costs at API rates, quota resets, and limit alerts. The dashboard includes data for the active Gemini account in Antigravity.

Vértice uses **Tauri 2**, with a Rust backend and a TypeScript interface compiled with Vite. It installs as a single `.exe` of about 5 MB.

| Tool | Usage | Limits | Several accounts |
|---|:-:|:-:|:-:|
| Claude Code | ✅ | ✅ | ✅ |
| Codex | ✅ | ✅ | ✅ |
| Gemini (Antigravity) | ✅ (approximate) | ✅ (with Antigravity open) | ❌ only one |

## What it is for

| Problem | What Vértice does |
|---|---|
| "How much do I have left before the limit?" | Shows each account's 5-hour and weekly limits, when they reset and, if you go fast, when you would reach 100%. |
| "I got blocked without noticing" | Windows notifications at 80%, at 95% and when the limit resets. |
| "I have a work account and a personal one" | Each project opens in VS Code with its account; several can be open at once. |
| "Is my plan worth it?" | Compares what you pay per month with what your usage would cost at API prices, and counts how often you hit the limit. |
| "Which project or conversation costs the most?" | Usage by project, model and hour of the day, and the most expensive conversations. |
| "This conversation is getting heavy" | Flags conversations over 150K tokens of context, so you can use `/compact` or start a new one. |
| "My weekly limit will go to waste" | "Use it or lose it" alert when less than 6 h are left and you used 60% or less. |

## Everyday use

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
| **Ctrl+Alt+J** | [Quick note](#quick-note-ctrlaltj): write to the chat without opening it. |

### Project launcher (Ctrl+Alt+P)

A small box: type part of the name (loose letters in order work, e.g. "fpr" → faro-project), move with **↑/↓** and press **Enter** to open it in VS Code with its account. The ones you open most come first. **Esc** or a click outside closes it.

### Floating widget

A small card always on top, semi-transparent (60%) and fully visible on hover. In one row (Claude | Codex | Gemini) it shows for each tool:

- the 5-hour and weekly limits as bars (Gemini: the quota of the most used model);
- the time until the reset;
- a sparkline of the last 14 days of tokens (input + output) with today's total.

Use:

- **Drag** it anywhere; it remembers the position.
- **Drag its left or right edge** to change the width. When it gets narrower, the columns go one below the other; the rows layout leaves out the chart, today's usage and the reset time, in that order, when they no longer fit. Each layout remembers its width, and a double click on the edge (or **Automatic**, in *Settings › Floating widget*) goes back to the automatic one.
- **Double click**: opens the panel.
- **Right click**: open panel, refresh or hide.
- Show/hide: *Floating widget* in the tray menu, or the **Vértice widget** shortcut.

### Chat

The widget's **💬** button opens a small window with a single conversation, where you write whatever you need: a note, a question about a project, about your notes or about anything. There is no project to choose, and no need to say whether it is a note or a question: the agent works out what it is and what you mean. It also opens from the tray menu, and the **💬** of each project in the widget opens it with its name already written.

- **Questions**: the agent reads and searches the files of the projects you added to Vértice to answer. If you ask about the code of one that is not there, it tells you it is not assigned to Vértice. It also knows what your notes say ("what do I have for tomorrow?") what your agents are doing at that moment and [what is going on in your computer](#what-is-going-on-in-your-computer).
- **Which company it is about**: chosen at the top, next to "Chat". It lists the groups of your projects and the main folders of your notes. With one chosen, the agent only gets its projects, its notes and the ones loose in the main folder, and what is new is kept in its folder. It stays that way until you choose another; **Everything** removes the limit.
- **Replying bit by bit**: click one or several lines of an answer to reply to them; another click takes one out, and **Remove** or **Esc**, all of them. An answer with a list stays **pinned to the top** as soon as you go on writing, with its own scroll, so there is no need to go back up. What you ask for changes right there, without writing the list again: a line can be changed, marked (done, dropped or seen to), **moved** to another section or next to another line ("take it to today", "put it first") and **taken out**. A line that moves keeps its number; one taken out is no longer shown, and the top says how many there are. **Undo**, in the answer, puts it back as it was. Replying by number also works ("the 4 is done"). The numbers of the list are kept: if you choose 11 and 13, the answer talks about **11** and **13**, and what has to be told apart inside one goes as 11.1, 11.2. While it is pinned, any other list goes with letters, so that a number is always one of those at the top. Any long answer can be pinned with the **pin** in its corner or with **Pin to the top**, at its end; **Unpin** puts it back in its place in the conversation, and nothing is deleted. Drag the **bar** between the pinned answer and the conversation to share the height; double click makes it automatic again.
- **Who answers**: chosen at the bottom, the agent together with its model. Each message can go to a different one, because the conversation is sent with it. Claude Code, Codex and Gemini (Antigravity) can be used if they are installed: Vértice uses each tool's command line or, if there is none, the one inside the Claude Code and Codex extensions for VS Code.
- **Setup**: the rest is in the app, in **Settings › Chat**: the account that answers, the folder of the notes and the transcription of recordings.
- **Images**: paste them with **Ctrl+V** (up to 6 per message), with or without text. In the conversation, a click enlarges them. An image is not kept in the notes: what it says is.
- **Dictating**: the microphone button writes what you say in the message; another click ends it and **Esc** drops it. It is transcribed on your computer, with the same as the [recordings](#recordings), which has to be installed once. A dictation lasts five minutes at most.
- **Names of projects**: just mention them. **@** looks for them by part of the name.
- **No waiting**: you can go on writing while it answers; what is new waits its turn.
- **Window**: it moves together with the widget. If you drag it somewhere else, it follows from there; closing and opening it brings it back next to the widget. **Minimize** (or **Esc**, or the widget's **💬**) puts it out of the way as it is, with what you were writing, and the **💬** brings it back; **closing** it drops what you have not sent. Either way, an answer on its way goes on. **+** clears the conversation.
- **What it can do**: besides answering, the agent runs commands and changes the files of your projects when you ask it to. How far it goes without asking you is chosen at the bottom, next to who answers:
  - **Read only**: it reads and answers. If you ask for a change in a project, it is noted as a task.
  - **Ask** (the one it starts with): it asks you before running a command or changing a file. Claude Code and Codex do not ask for commands that only read; Gemini asks for all of them.
  - **Accept edits**: it changes the files of your projects without asking. It still asks for commands, for deleting a file, for files outside your projects and for those that begin with a dot or are in a folder that does (`.env`, `.git`…).
  - **Automatic**: the agent itself judges what is safe. What looks risky it asks you, or does not do.
- **When it asks**: a card says in words what it is for. The switch **What it is for | Command** shows the command as it is; for a file, the change line by line. **Allow** is for that one; **Allow all in this answer**, for whatever is left until it finishes answering; with **Don't allow**, it goes on without doing it and tells you what was left undone. The explanation is written by the agent: if something looks odd, look at the command. Nothing is done until you answer, and if the chat is not in view you get a notification.
- **Usage**: each message counts against the account's limits. What you have spent in the chat is in **Activity › Chat**. With Claude Code and Codex no conversation is left in the tool, so it does not show up in the other tabs of Activity or in Agents.
- **Format**: what you write and what the agent answers are shown with their Markdown format.
- **Keys**: **Enter** sends, **Shift+Enter** adds a line and **Esc** minimizes (first, it closes the open note or takes out the lines chosen).

The button can be removed in **Settings › Floating widget**.

#### Reminders and planned tasks

Ask for them in your own words, and the answer shows what was planned, with its day and hour.

| You say | What happens |
|---|---|
| "Remind me tomorrow at 15:00 to call Ana" | At that time a Windows notification shows and stays on screen until you see to it, with **Done**, **In 10 min** and **In 1 hour**. |
| "Remind me every Monday at 9 to send the report" | The same, and it repeats. It can be every day, some days of the week or every month. |
| "Every Friday at 17:00 tell me which projects have changes not pushed" | At that time the agent does it by itself, and you get a notification with what matters most; the whole answer stays in the chat. |
| "What do I have planned?", "move the one about Ana to 17:00", "drop the Monday one" | It tells you, changes it or takes it out. |

- **What is still to be done**: a reminder that has rung stays at the top of the chat, and as a dot on the widget's **💬**, until you press **Done** or put it off (10 minutes, 1 hour or tomorrow at the same time).
- **The clock at the top** of the chat shows everything that is planned and lets you take it out. It is there when there is something.
- **If the computer was off**, or Vértice closed, at that time, it tells you as soon as it starts. What repeats rings only once, even if several were missed.
- **Planned tasks only read**, whichever mode you choose: nobody would be there to give permission. Each one counts against the account's limits, like a message, and is done by the last agent you used in the chat.
- **Undo**, in the answer, takes out what was planned.

**Settings › Chat › By itself** has two ready to use, off to begin with, with the day and hour you choose:

- **Morning summary**: what your notes have for today, what is overdue, the reminders of the day and the projects left halfway. If the computer was off at that time it comes when you turn it on, unless more than six hours have gone by.
- **What I did this week**: what is explained below, every week.

#### What you did

Ask "what did I do today?", "what did I do this week?" or "write last month's report for that company". It tells you by company and project from your commits (the ones with your git email), what you asked Claude Code and Codex for, and what you noted.

The **time is an estimate**: it adds up the time between one message or commit and the next, leaving out breaks of more than 15 minutes. It knows nothing of meetings, nor of what you did outside the editor.

#### What is going on in your computer

Ask it in your own words. It works in any mode, also in **Read only**, because it is Vértice that looks it up.

| You ask | What it tells you |
|---|---|
| "Who is using port 3000?", "which project has a port open?" | The program, the project and folder it is of, since when, and who opened it: you from VS Code or a terminal, or an agent. |
| "Which containers do I have?" | The Docker ones, with their ports and their project if they come from a compose file. If Docker Desktop is closed, since when. |
| "Who was using Docker?", "which agent used ffmpeg yesterday?" | The conversations of Claude Code, Codex and Antigravity that ran it, with their project, the hour and the commands. |

- **It covers the whole computer**, even with a company chosen at the top: who has a port open may be a project of another one.
- **Who has used something** is looked for in the last two days and, if nobody has, in the last month, which may take up to 20 seconds. If you say which days ("last week"), only in those.
- **What it cannot know**: what you typed in a terminal yourself, because that is kept with no hour; which ports were open before, unless an agent's command names them; and the folder of Windows services and of programs run as administrator.

#### Quick note (Ctrl+Alt+J)

From any program, it opens a line to write to the chat without opening it: something to note, a reminder or a question. **Enter** sends it and the line closes; the result comes in a notification and stays in the chat. The agent chosen there answers, in the same mode, but about all your projects and notes, even if the chat is limited to one company.

#### Notes

What is to be kept goes to its place in your notes, and the answer says which one.

- **Where they are kept**: in the folder you choose in **Settings › Chat**. It can be an Obsidian vault (Vértice finds the ones on the computer), the folder of another app that uses text or Markdown files, or a new one in *Documents*.
- **Reading and changing them here**: the sheet button, at the top, shows your notes: the last ones changed and, under them, your folders, closed and with how many notes each one has. A click opens the folder or the note, in the same window, and the folders you leave open are remembered. Typing in the search box leaves only the ones with those words in their name or in that of their folder, with or without accents. The arrows and **Enter** work too. A note also opens from the links in answers and in other notes. Its tasks can be ticked and, with **Edit**, its text changed (**Ctrl+S** saves). If the note changed somewhere else while you were editing it, it is not saved and you are told. The arrow on the right opens it in its own app.
- **How they are filed**: following the order your notes already have. What you say wins: "this is urgent", "it goes in that project". If you state a rule for good ("from now on, invoices go in Finance"), it is kept in the note *Rules for my notes*, which you can edit.
- **Rules to start with**: the chat brings a few (how to number, what to do with what is urgent or was already noted) and follows them from the first message, even with no folder for the notes. When you choose a folder they are written in *Rules for my notes*, for you to see and change: what that note says wins. If you already have a note with that name, it is left as it is.
- **Dates**: everything is of today unless you say otherwise. If a task is for another day ("tomorrow", "on Friday", "January 5"), it gets that date and the place your notes have for it.
- **What was already there**: if something is already noted or already done, it says so and does not repeat it. If the note is about one of your projects, **Is it in the code yet?** looks for it in its files.
- **Doubts**: what cannot be filed with confidence is not guessed and does not interrupt you. It is kept and asked when you press **Finish**, or when you say you are done, with suggested answers. What you leave unanswered stays for the next time.
- **Undo**: each answer can be undone, unless what it wrote has changed since. What you wrote is also kept word for word in *Note sessions*, one file per day, with where each thing went.

#### Recordings

The sound wave button, or dropping audio or video files on the window, turns a recording into text and files what it says. The transcript and a summary stay in the *Meetings* folder, with the day of the recording (the one in its name or folder or, if there is none, the file's).

It is transcribed on your own computer. The first time you have to install something to do it with, in **Settings › Chat**: Vértice looks at the processor, the memory, the graphics card and the free space, and recommends an option. Recordings dropped before installing it wait, and are transcribed when it ends.

| Option | When it suits |
|---|---|
| **With the graphics card** | With an NVIDIA card with 4 GB or more. The most accurate and the fastest. |
| **With the processor** | Without that card, with 8 threads and 8 GB of memory or more. As accurate, slower. |
| **Light** | With less memory or a more modest processor. It makes more mistakes, above all in names. |
| **Minimal** | For computers with very little memory. The text needs reviewing. |

You can also ask the agent: "what suits me to transcribe?". An automatic transcript does not say who is speaking and may have words wrong.

### Notifications

They can be turned on or off in **Settings**, except reminders and the answers of the chat, which come because you asked for them.

| Alert | When |
|---|---|
| **Limit alerts** (on by default) | When an account's 5-hour or weekly limit passes 80% and 95% (with the projection if there is one), and when that limit resets. Once per window, also across restarts. |
| **Use it or lose it** | When a weekly limit resets in less than 6 h and you used 60% or less. Once per week and account. |
| **Weekly summary** | Monday from 8:00 (or the first time the app opens that week): last week's tokens and estimated cost per tool, the change from the week before and the top project. |
| **Agents that finish or wait for you** (on by default) | When Claude Code or Codex end a job of more than a minute, ask you something or wait for your permission, in VS Code or in a terminal. Not when the window of that project is in front of you. Antigravity is not detected. |
| **Projects left halfway** (on by default) | Monday to Friday, from 9:00: changes not committed or not pushed for more than two days, once a week for each project. And when the GitHub checks fail on something you have just pushed, if its program [`gh`](https://cli.github.com) is installed and signed in; the notification opens the check. |
| **Reminders** | At the time you asked for, with buttons to mark them as done or put them off. |
| **Chat** | When an answer ends, or asks for permission, and the chat is not in view. Also with the result of a planned task. |

**Notifications with a destination**: clicking an alert while it is on screen opens the panel where it belongs (limits → Home, weekly summary → Activity, sign-in → Accounts, agents → Agents, projects → Projects), or the chat if it comes from it. Windows does not tell the app about clicks made later from the Notification Center.

## Panel sections

The side menu remembers the last section. The panel is meant for non-technical users:

- each section has a sentence saying what it is for;
- hard terms have a **"?"** that explains them on hover;
- advanced data (cache, table by model, git branches, 📄 instruction files, log) only shows with **Settings › Show technical details**.

| Menu | Contents |
|---|---|
| Home | Each account's limits and the usage of today and the week. |
| Activity | Usage by period, model, hour and project. |
| Agents | What Claude Code, Codex and Antigravity are asking and answering each other, live. |
| Accounts | Accounts, sign-ins, plan and times the limit was hit. |
| Projects | Projects and the account each one opens with. |
| Alerts | High usage, long conversations, and sign-in warnings. |
| Settings | Language, alerts, shortcuts, backup, diagnostics… |

### Home

- **One card per tool**: the limits of **each account** and their reset, tokens and estimated cost of today and 7 days, and the 14-day chart.
- **Start guide**, while something is missing: what to install, connecting an account, adding a project and starting to work (see [Getting started](getting-started.md#connect-your-first-account)).
- **Projection**: under a limit, "At this pace you reach 100% in …" when, at the average pace since the window started, it would hit 100% before the reset.

### Activity

Filters: period (**today / 7 / 30 / 90 days**) and **All / No cache**.

- **Totals per tool** with cost and **change** against the previous period of the same length (▲ more, ▼ less).
- **Daily chart** and **table by model**, with cost and **Cache %** (share of the input read from cache, much cheaper; amber when below half).
- **Hours**: day-of-week × hour grid with the period's tokens and the peak slot.
- **By project**: folder where each conversation ran, that folder's account, tokens, Cache %, change (periods up to 30 days) and cost.
- **Conversations**: title (your first request), project, tool, last activity, main model, tokens and total cost.
- **Chat**: what has been spent in Vértice's [chat](#chat) by agent, with its total and its daily chart. It counts from when this tab exists. Of an answer you stop, it counts what Claude Code had reported until then; Codex and Gemini only report at the end. Gemini's is in the other tabs too, because Antigravity keeps its history.

### Agents

When a Claude Code conversation puts Codex or Antigravity to work, this shows **who asked whom for what, and what came back**, as it happens.

- **Each circle is a conversation** (orange Claude Code, blue Codex, green Antigravity; the white one is you) and **the dots around it** are what it said and did: messages, commands, images, errors in red. A filled, glowing circle is working now; a hollow one is idle or finished.
- **Lines are tasks.** Solid: the command Claude Code launched the other tool with was seen. Dashed: deduced from the folder and the time ("probable"). Antigravity's thin lines are its own sub-agents.
- **Click a circle, a dot or a line** to open, on the right, what it was told, what it answered and every step, newest first. Generated images show right there; click to enlarge.
- **Project** filters by the folder the Claude Code conversation was opened in and **Conversation** leaves a single one with everything it launched (also from the detail panel, "Show only this conversation"); **1 h / 4 h / 12 h / 24 h** sets how far back to look. Drag to move, scroll to zoom, drag a circle to place it; **Fit** shows everything again.

It only reads while the section is open, and nothing is stored or leaves the computer (see [Data and privacy](data-and-privacy.md)). Internal reasoning the tools do not write to their history does not appear.

### Accounts

Your accounts (your normal VS Code one and the ones you create), who is signed in to Claude and Codex, and their limits. Gemini is shown apart and read-only. Under each tool:

- **Plan**: enter what you pay per month and it is compared with what the last 30 days would cost at API prices ("4.1× value"). A project's usage counts for the account that opens it (the normal one if none).
- **Limit hits**: how many times it reached 100% (5 h or weekly) in 30 days, how long it was blocked, and the weekly peak of the last 4 weeks.
  - 3 hits or more → "your plan falls short".
  - No hits and 3 weeks under 50% → "a lower plan might be enough".
- **API key** or **Cloud provider** instead of the limits, when that account does not use a plan (see [Use an API key](#use-an-api-key)).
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

### Alerts

Lists accounts nearing their limits, active conversations with a large context, and sign-in or data-reading issues.

For Claude Code and Codex conversations active in the last six hours, Alerts flags the ones whose latest turn used more than 150,000 context tokens. It estimates the cost of the next message with a warm or expired cache.

### Settings

- **Language** (English / Español), start with Windows, widget, theme.
- Limit alerts, weekly summary, and alerts about agents and projects.
- **Chat**: agent, model and account that answer, folder of the notes, transcription of recordings and dictations, and what it does by itself (morning and weekly summaries).
- Explorer menu, Start-menu shortcuts, keyboard shortcuts.
- Cloud backup.
- **System check** ("Check now"): VS Code, Claude Code and Codex installed, PowerShell, Vértice's installation and its VS Code extension (with an **Install** / **Update** button), data folder, histories, Antigravity, each account's sign-in, start with Windows, Explorer menu, shortcuts and age of the price table, with how to fix what fails.
- **Version**: which one you have, a button to look for a new one, and whether Vértice tells you about them.
- **Show technical details**, log and data folder.

## Manage accounts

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

### Use an API key

With an API key each use is charged and there are no 5-hour or weekly limits. Vértice shows **API key** in that account and its cost of the last 30 days at API prices, which is an estimate: the real one is in your provider's console.

- **Claude Code**: press **I have an API key** in the account, open its settings file, write the key between the quotes and press **Refresh**. The key stays in that account's `settings.json`, where Claude Code takes it from.
- **Codex**: press **Connect ↗** and choose **Use API Key** in the Codex panel of that window.
- **Amazon Bedrock, Google Vertex AI or Microsoft Foundry**: set them up in Claude Code as always. The account shows **Cloud provider**.

**If you pay for a plan and also have a key**, Claude Code uses the key. When it is in the Windows variables (`ANTHROPIC_API_KEY`), it does so in every account. Vértice warns you in Accounts, in Alerts and in the System check. To use your plan, remove that variable and open Vértice again.

### Remove an account

With **✕**. Its projects move to the normal account. Its sign-in folder **stays on disk** (delete it by hand if you want).

### Notes

- There is no "switch account": each project opens directly with its own, and several can be open at once.
- **Gemini: one account only**, the one signed in to Antigravity.

## Manage projects and workspaces

Every folder or workspace you add opens in VS Code with the account you choose.

### Add and manage

- **+ Add folder** / **+ Workspace**: choose the account, then the folder or the `.code-workspace` (you can pick several).
- In each row: change the account from its drop-down list (it applies as soon as you pick it), **Open**, or remove it with **✕** (nothing is deleted from disk).
- The list is a **tree**: common parent folders are grouped (e.g. `C:\proyectos` › `acme` › store) and each group folds with a click.

### How it opens

- Always in **your own VS Code** (usual extensions, settings and history), in a new window.
- Only that window gets `CLAUDE_CONFIG_DIR` / `CODEX_HOME` with the account's folder: VS Code passes the command line's environment only to the window it opens.
- If the folder is already open in another window, **Open** brings it to the front or asks whether to reopen it.
- **VS Code profile**: a folder opened before keeps its profile. A new folder, or the sign-in window, gets `--profile` with the profile you use most, so it does not open with the default one (with other extensions, e.g. without Codex).
- `--user-data-dir` is not used: that separate instance does not know your profiles and once deleted from disk extensions only your profile used.

### Terminal with the account

The **>_** button (in Projects, in each widget project and in the launcher, or **Ctrl+Enter** there) opens Windows Terminal (or PowerShell if it is not installed) in the project's folder with its account: the shell sets `CLAUDE_CONFIG_DIR` / `CODEX_HOME` itself, so `claude` and `codex` typed there use it. With the normal account it clears them. Other terminals you open by yourself keep the normal account.

### After restarting VS Code

The windows VS Code restores come back **without** the account's variables. **⟳ Sync windows** (in Projects, or in the tray menu) checks the folders that have an account of their own and closes and reopens only those open without it (`open.ps1 -Reopen`, without asking; it exits with code 10 when it reopened). The [VS Code extension](#vs-code-extension) also does it by itself.

### Opening without the panel

Both are turned on the first time and can be turned off in Settings.

- **Explorer menu**: right-click a folder, inside a folder or on a `.code-workspace` → **Open in VS Code with its account**. In Windows 11 it is under "Show more options" (or Shift + right click). For `.code-workspace` files it is also in the short menu: **Open with → VS Code with its account**.
  - A top-level item in the Windows 11 menu would need the app to be an MSIX package, so it is not used.
  - Registry keys: `HKCU\Software\Classes\…\shell\VerticeVSCode` and `HKCU\Software\Classes\Vertice.VSCodeAccount`.
- **Start menu** → folder **VS Code (Vértice)**, with one shortcut per project: type its name in Start and press Enter.

Both run `vertice.exe --open <path>`. A subfolder uses the account of the added folder that contains it; a folder outside the list opens normally. If the app is in the tray it does the work; if not, it starts, launches VS Code and quits.

## VS Code extension

**Problem:** a window opened **from inside VS Code** (File › Open Recent, dragging a folder…) inherits the environment of the window it was opened from, so Claude Code and Codex would use the wrong account.

**Solution:** when Vértice is installed it installs a small extension (`vscode/`, embedded in the `.exe`), in the default profile and in each of yours, that fixes it by itself, with no clicks:

- It starts before Claude Code and Codex and, if the project belongs to another account, sets that account's `CLAUDE_CONFIG_DIR` / `CODEX_HOME` in the window's extension host and its new terminals.
- If Claude Code or Codex were already running (a restored panel), Vértice reopens the window with its account without asking (`vertice.exe --reopen <path>` → `open.ps1 -Force`).
- Shows the window's account in the **status bar**.
- Command: **Vértice: reopen this project with its account**.
- Follows Vértice's language (or VS Code's when Vértice has none saved).

It only reads Vértice's `folders.json` and `settings.json`.

If it is missing from a profile or is another version (e.g. VS Code was installed after Vértice), **Settings › System check** says so and offers **Install** or **Update**, with the copy the `.exe` carries. From the project folder it also works with:

```powershell
.\vscode\install-extension.ps1
```

## Screenshots

The screenshots use invented accounts, projects and data.

- [Home](../images/en/home.png)
- [Activity](../images/en/activity.png)
- [Agents](../images/en/agents.png)
- [Accounts](../images/en/accounts.png)
- [Projects](../images/en/projects.png)
- [Alerts](../images/en/alerts.png)
- [Settings](../images/en/settings.png)
- [Project launcher](../images/en/launcher.png)
- [Widget](../images/en/widget.png)
- [Widget with projects](../images/en/widget-projects.png)
- [Chat](../images/en/chat.png)
- [Permission in the chat](../images/en/chat-permission.png)
- [Notes in the chat](../images/en/chat-notes.png)
- [Reminders and planned tasks](../images/en/chat-reminders.png)
- [Quick note](../images/en/quick-note.png)
