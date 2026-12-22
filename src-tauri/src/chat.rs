//! The chat: one conversation where the user writes whatever comes up, and the agent works out
//! what it is (a question, something to keep in the notes, both) and which project it is about.
//!
//! Every message is one run of the chosen tool (cli.rs), which can read the added projects but
//! change nothing. What it needs goes with the message: the notes (notebook.rs), the project it
//! names and what the agents are doing (context.rs), and the last messages. Nothing is resumed,
//! so any message may be answered by another agent, model or account. The answer ends, if there
//! is something to keep, with the list of changes to the notes, which Vértice makes (filing.rs).
//!
//! What cannot be placed with confidence is not guessed: it becomes a question, kept until the
//! user finishes. Messages can be sent while the ones before are being answered.
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use chrono::{Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tauri_specta::Event;

use crate::cli::{self, hidden, kill_tree, ChatAgent, ChatStep, Live, Place, StepKind};
use crate::context;
use crate::engine::{lock, Core};
use crate::filing::{self, log_folder, parse_day, raw, rules_note, shown, weekday, NoteChange, NoteKnown, Touched};
use crate::folders::{folder_name, Project};
use crate::i18n::{es, tr};
use crate::notebook::{self, Note};
use crate::speech::{is_audio, Speech, SpeechView};
use crate::util::{now_ms, write_atomic, Result};

const MAX_MESSAGES: usize = 150;
const MAX_TEXT: usize = 60_000;
/// What is sent of the notes and of the projects named, in bytes.
const DIGEST_MAX: usize = 70_000;
const MAPS_MAX: usize = 30_000;
/// What is sent of the conversation: messages and bytes.
const BEFORE: usize = 10;
const BEFORE_MAX: usize = 14_000;
/// Changes that can be undone.
const MAX_UNDO: usize = 25;
/// The page is told about new text at most this often.
const EMIT_EVERY: std::time::Duration = std::time::Duration::from_millis(80);

// ---------------- what the page sees ----------------

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum ChatRole {
    User,
    Agent,
    Error,
}

/// A question for the end.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, specta::Type)]
pub struct ChatDoubt {
    pub id: i64,
    pub note: String,
    pub question: String,
    pub options: Vec<String>,
    /// Day of the notes it comes from: its answer is filed with them.
    pub day: String,
    /// The user left it for another time.
    pub left: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, specta::Type)]
pub struct ChatMessage {
    pub id: i64,
    pub role: ChatRole,
    pub text: String,
    pub at: i64,
    pub changes: Vec<NoteChange>,
    pub known: Vec<NoteKnown>,
    /// How many questions it left for the end.
    pub doubts: u32,
    /// Its changes can be undone.
    pub can_undo: bool,
    pub undone: bool,
    /// The user stopped this answer.
    pub stopped: bool,
    /// What failed can be tried again.
    pub can_retry: bool,
    /// It failed for something that is set up in Settings.
    pub settings: bool,
}

#[derive(Serialize, Clone, Debug, specta::Type)]
pub struct NotesPlace {
    pub path: String,
    pub name: String,
    pub obsidian: bool,
}

#[derive(Serialize, Clone, Debug, specta::Type)]
pub struct ChatView {
    /// A later one has a higher number: they may arrive out of order.
    pub n: i64,
    /// Where the notes are kept; none until the user chooses.
    pub place: Option<NotesPlace>,
    /// Folders of notes found on this computer to choose from.
    pub found: Vec<NotesPlace>,
    pub messages: Vec<ChatMessage>,
    pub doubts: Vec<ChatDoubt>,
    /// The user is finishing: it is time to ask what was left.
    pub ending: bool,
    pub busy: bool,
    /// The answer so far and what the agent is doing, while busy.
    pub partial: String,
    pub step: Option<ChatStep>,
    /// Waiting for their turn.
    pub queued: u32,
    /// Recordings waiting for something to transcribe them with.
    pub waiting: u32,
    /// Something was filed since the user last finished.
    pub open: bool,
    pub speech: SpeechView,
}

/// The `chat` event: something changed, and this is how everything is now.
#[derive(Serialize, Clone, specta::Type, tauri_specta::Event)]
#[tauri_specta(event_name = "chat")]
pub struct ChatEvent(pub ChatView);

/// The `chat-live` event: how the answer on its way is going.
#[derive(Serialize, Clone, specta::Type, tauri_specta::Event)]
#[tauri_specta(event_name = "chat-live")]
pub struct ChatLive {
    pub partial: String,
    pub step: Option<ChatStep>,
}

/// Who answers.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, specta::Type)]
pub struct ChatBy {
    pub agent: ChatAgent,
    pub account: String,
    /// "" = the tool's own.
    pub model: String,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, specta::Type)]
pub struct ChatAnswer {
    pub id: i64,
    pub text: String,
}

// ---------------- what is kept ----------------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
enum Work {
    Message(String),
    /// What the user answered to the questions, each with its note.
    Answers(Vec<(ChatDoubt, String)>),
    Audio(PathBuf),
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Job {
    by: ChatBy,
    work: Work,
    /// The message with what the user wrote.
    message: i64,
    /// It was written with the questions of the end on screen: it may answer them.
    asked: bool,
}

/// How to take back the changes of a message.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct Undo {
    id: i64,
    /// Day of the notes, whose record says it was undone.
    day: String,
    files: Vec<Touched>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Saved {
    place: String,
    messages: Vec<ChatMessage>,
    doubts: Vec<ChatDoubt>,
    /// What is waiting or being done: if the app closes, it is offered again.
    queue: VecDeque<Job>,
    failed: Vec<(i64, Job)>,
    waiting: Vec<(ChatBy, PathBuf)>,
    #[serde(skip)]
    ending: bool,
    /// The message that closed the last session of notes.
    ended: i64,
    undo: Vec<Undo>,
    last_id: i64,
}

#[derive(Default)]
struct Now {
    busy: bool,
    partial: String,
    step: Option<ChatStep>,
    pid: u32,
    stopped: bool,
}

pub struct Chat {
    file: PathBuf,
    /// Where the tools run: an empty folder.
    dir: PathBuf,
    saved: Mutex<Saved>,
    now: Mutex<Now>,
    views: AtomicI64,
}

// ---------------- what the agent is told ----------------

const SYSTEM: &str = "You are the assistant behind a small chat window on the desktop. The user writes there whatever comes up: notes to keep, questions about their projects, their notes or their agents, or about anything else. You work out which it is and which project it is about, and give what is asked. You can read and search but not change anything: the app files the notes the way your answer says.";

const RULES: &str = r#"How to answer the message at the end.

Work out by yourself what it is; one message may be several things, each treated in its own way. Never ask whether it is a note or a question, or which project it is about, when the message, the conversation, the notes or the list of projects tell it.
- Something they want to know: answer it in Markdown, short and direct, in the language of the user. About a project, look at its files before answering: go straight to the ones that matter with its map, if it is above, and name them by their path inside the project. About the notes (what is left to do, what was agreed, what there is for a day), the notes above are enough. About the agents, what is said of them above. About something recent, search the web. The rest, from what you know.
- Something to keep (a task, a reminder, an idea, a requirement, a fault, an agreement, something that was done or has changed): file it as said below. Use no tool for it: all you need is here. If they ask you to change a project yourself, file it as a task and say in one line that it is noted, not done: nothing can be changed from here.

To file, end the answer with one block and nothing after it:
<notes>{"changes":[
  {"op":"task","file":"path","section":"Heading > Inner heading","top":false,"text":"- [ ] ...","project":""},
  {"op":"note","file":"path","section":"","text":"- ...","project":""},
  {"op":"edit","file":"path","old":"existing line","new":"the line after the change"},
  {"op":"move","file":"path","to":"new path"}],
 "known":[{"file":"path","text":"the line that already says it","done":false}],
 "doubts":[{"note":"what the user wrote about it","question":"...","options":["best guess","..."]}],
 "answered":[],"end":false,"date":""}</notes>
The app does what it says and shows the user where each thing went. So do not repeat it outside the block, and never say that something is filed without a block. With nothing else to say, the answer is the block alone. A question by itself files nothing: then there is no block.

How to fill the block:
1. Split what is to keep into separate ideas. Each one ends up in exactly one of changes, known or doubts. Never leave one out.
2. What the user says wins: where it goes, for when, how urgent. If they state a rule for the future ("from now on..."), also write it in the note {rules} (op "note") and follow it. If that note exists, its rules win over these.
3. Follow the order the notes already have: what their index or guide says, their sections, how their tasks are written, their language. Use the existing notes; make a new one only when nothing fits, named and placed like its neighbours. If there is no order yet, start simple: one note for tasks and one note per project or subject, in a folder per area when there are several.
4. "task" is for something someone has to do. It goes in the list of tasks of these notes, in the section that fits. "section" is the path of headings, or of labels in bold on their own line, as they are written, from the outer to the inner one. Write it like its neighbours, usually "- [ ] ...". If it is urgent, start it with 🔴 and use "top": true.
5. A task without a date is of today, and you do not write today's date yourself. When the user says it is for another day, put that date in the text as {date_format} and place it with that day: in the note or the section the notes have for it (that date, tomorrow, this week, later...) or, if they have none, in the list of tasks.
6. "note" is for ideas, requirements, faults and information. It goes in the note of its project or subject. Give a "section" only when one clearly fits; otherwise leave it "" and the app puts it under the day it was noted.
7. "edit" changes what is there: something done, a new date, a correction. "old" is the existing line, exactly as it is. Only when the user says so. To take a line to another section, "edit" it with "new":"" and add it again, whole, with "task" or "note".
8. Before adding anything, look whether it is there. If it is, put it in "known", with "done": true when it is marked or described as done; if the user adds something new to it (a date, urgency, a detail), use "edit" on that line instead. A mention in a report or a transcript is not a task: a task the user asks for is still added.
9. When you cannot tell with fair confidence what an idea means or where it goes, do not guess: put it in "doubts" with one short question, understandable on its own, and 2 to 4 options, best guess first (not "other": they can always write something else). They are asked when the user finishes, so leave there only what really needs them, and not what is already among the pending questions.
10. Fix the spelling and keep the meaning, the names and the figures. Add nothing of your own.
11. "project" is the name, as it is in the list of projects, of the one the idea is about, or of the folder inside it, when it is about its software; otherwise "".
12. "answered" has the numbers of the pending questions that the message answers; file what they were about accordingly. "end" is true when the user says they are done or asks for the pending questions: the app then asks them, so you do not. "date" is only for when they say the notes themselves are of another day, as YYYY-MM-DD."#;

const FROM_AUDIO: &str = r#"This time there is only something to file: the transcript of a recording, made by a program. It does not say who speaks and some words are wrong, above all names. Take out what is worth keeping: agreements, tasks (with who has to do them, if it is said), ideas and requirements by project, dates. Leave out small talk and what was only being thought aloud. Put nothing that is not in the transcript. Names you are not sure of go in "doubts", 6 at most.
Also add "summary" to the block: Markdown in the language of the recording, 40 lines at most, with what was talked about, what was agreed, the tasks and who has them, and what was left to confirm."#;

/// Everything that goes with a message.
struct Prompt<'a> {
    /// None if the user has not said where they keep them.
    notes: Option<&'a [Note]>,
    projects: &'a [Project],
    /// Maps of the projects named and what the agents are doing.
    context: &'a str,
    machine: &'a str,
    before: &'a str,
    /// What the user has been talking about, to choose the notes that go.
    about: &'a str,
    pending: &'a [ChatDoubt],
    /// Day of what there is to file, if it is not today.
    day: Option<NaiveDate>,
    today: NaiveDate,
    what: &'a str,
    audio: bool,
}

impl Prompt<'_> {
    /// In the order that changes least first.
    fn text(&self) -> String {
        let mut s = match self.notes {
            None => String::new(),
            Some([]) => "<notes_index>\n(The folder is empty: there are no notes yet.)\n</notes_index>\n".into(),
            Some(notes) => notebook::digest(notes, &format!("{}\n{}", self.what, self.about), DIGEST_MAX, log_folder()),
        };
        let mut projects = String::new();
        for p in self.projects {
            projects += &format!("{}: {}\n", p.name, p.dirs.iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join("; "));
            for d in &p.parts {
                projects += &format!("  - {}: {}\n", folder_name(d), d.display());
            }
        }
        s += &format!("\n<projects>\n{projects}</projects>\n{}", self.context);
        s += &format!("<computer note=\"for when they ask what suits them to transcribe recordings, which is installed in Settings, Chat\">\n{}</computer>\n", self.machine);
        if !self.before.is_empty() {
            s += &format!("<conversation note=\"what was filed is already in the notes\">\n{}</conversation>\n", self.before);
        }
        if !self.pending.is_empty() {
            let list: String = self.pending.iter().enumerate().map(|(i, d)| format!("{}. {} — {}\n", i + 1, d.note, d.question)).collect();
            s += &format!("<pending_questions>\n{list}</pending_questions>\n");
        }
        s += &format!("\n{}\n", RULES.replace("{rules}", rules_note()).replace("{date_format}", if es() { "DD-MM-YYYY" } else { "YYYY-MM-DD" }));
        if self.audio {
            s += &format!("\n{FROM_AUDIO}\n");
        }
        if self.notes.is_none() {
            s += "\nThe user has not said yet where they keep their notes. If there is something to file, the block is just <notes>{}</notes>: the app tells them how to choose it.\n";
        }
        let named = |d: NaiveDate| format!("{} {}", weekday(d), shown(d));
        let from = self.day.unwrap_or(self.today);
        let after: Vec<String> = (1..8).map(|n| named(from + Duration::days(n))).collect();
        s += &format!("\nToday is {}.", named(self.today));
        if let Some(day) = self.day.filter(|d| *d != self.today) {
            s += &format!(" What there is to file is of {}: \"tomorrow\" and the like count from it.", named(day));
        }
        s += &format!(" The days after: {}.\n", after.join(", "));
        s += &format!("\n<{0}>\n{1}\n</{0}>", if self.audio { "transcript" } else { "message" }, self.what);
        s
    }
}

fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

fn cut(s: &str, max: usize) -> String {
    let mut out: String = s.trim().chars().take(max).collect();
    if out.len() < s.trim().len() {
        out.push('…');
    }
    out
}

impl Saved {
    fn next(&mut self) -> i64 {
        self.last_id = now_ms().max(self.last_id + 1);
        self.last_id
    }

    fn push(&mut self, role: ChatRole, text: String) -> &mut ChatMessage {
        let id = self.next();
        self.messages.push(ChatMessage {
            id,
            role,
            text,
            at: now_ms(),
            changes: Vec::new(),
            known: Vec::new(),
            doubts: 0,
            can_undo: false,
            undone: false,
            stopped: false,
            can_retry: false,
            settings: false,
        });
        let over = self.messages.len().saturating_sub(MAX_MESSAGES);
        self.messages.drain(..over);
        self.messages.last_mut().expect("just added")
    }

    fn fail(&mut self, why: String, job: Job) -> &mut ChatMessage {
        let id = self.push(ChatRole::Error, why).id;
        self.failed.push((id, job));
        let m = self.messages.last_mut().expect("just added");
        m.can_retry = true;
        m
    }

    /// The last messages and what was done with them, for "that one is urgent" or "and where is
    /// it used?". `now`: the message being answered; from it on, the user's are still waiting.
    fn before(&self, now: i64) -> String {
        let mut out: Vec<String> = Vec::new();
        let mut size = 0;
        for m in self.messages.iter().rev().filter(|m| m.role != ChatRole::User || m.id < now) {
            let text = match m.role {
                ChatRole::User => format!("User: {}\n", cut(&m.text, 1500)),
                ChatRole::Agent if m.undone => "You filed something that the user has undone.\n".into(),
                ChatRole::Agent => {
                    let said = if m.text.is_empty() { String::new() } else { format!("You: {}\n", cut(&m.text, 2500)) };
                    m.changes.iter().fold(said, |s, c| s + &format!("Filed in {}: {}\n", c.file, cut(&c.text, 300)))
                }
                ChatRole::Error => continue,
            };
            size += text.len();
            if size > BEFORE_MAX || out.len() == BEFORE {
                break;
            }
            out.push(text);
        }
        out.reverse();
        out.concat()
    }

    /// What the last messages of the user were about, and where what they said was filed. Not the
    /// answers: they speak of too many things.
    fn about(&self, now: i64) -> String {
        let last = self.messages.iter().rev().filter(|m| m.id < now).take(6);
        last.map(|m| if m.role == ChatRole::User { cut(&m.text, 1500) } else { m.changes.iter().map(|c| format!("{} {}\n", c.file, cut(&c.text, 300))).collect() })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// What the user wrote before `now`, to know what "it" is.
    fn last_said(&self, now: i64) -> &str {
        self.messages.iter().rev().find(|m| m.role == ChatRole::User && m.id < now).map_or("", |m| &m.text)
    }

    /// The user is done: what is left is asked now.
    fn finish(&mut self) {
        self.ending = true;
        self.doubts.iter_mut().for_each(|d| d.left = false);
    }

    /// Closes the session of notes once everything is filed and there is nothing left to ask.
    fn settle(&mut self) {
        if !self.ending || !self.queue.is_empty() {
            return;
        }
        // Something could not be filed: it is seen to first.
        if self.messages.last().is_some_and(|m| m.role == ChatRole::Error) {
            self.ending = false;
            return;
        }
        if self.doubts.iter().any(|d| !d.left) {
            return;
        }
        self.ending = false;
        let done: Vec<&NoteChange> = self.messages.iter().filter(|m| m.id > self.ended && !m.undone).flat_map(|m| &m.changes).collect();
        let files: std::collections::HashSet<&str> = done.iter().map(|c| c.file.as_str()).collect();
        let (n, f, left) = (done.len(), files.len(), self.doubts.len());
        let mut text = match (es(), n) {
            (true, 0) => "**Listo.** No hubo cambios en tus notas.".to_string(),
            (false, 0) => "**Done.** Your notes did not change.".to_string(),
            (true, _) => format!("**Listo.** {n} {} en {f} {}.", if n == 1 { "cambio" } else { "cambios" }, if f == 1 { "nota" } else { "notas" }),
            (false, _) => format!("**Done.** {n} {} in {f} {}.", if n == 1 { "change" } else { "changes" }, if f == 1 { "note" } else { "notes" }),
        };
        if left > 0 {
            text += &if es() { format!(" Preguntas pendientes: {left}.") } else { format!(" Questions left: {left}.") };
        }
        self.ended = self.push(ChatRole::Agent, text).id;
    }
}

impl Chat {
    pub fn load(data_dir: &Path) -> Self {
        let file = data_dir.join("chat.json");
        let mut saved: Saved = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        // The app closed with work to do: it is not repeated on its own.
        for job in std::mem::take(&mut saved.queue) {
            saved.fail(tr("Vértice closed before answering this.", "Vértice se cerró antes de responder esto.").into(), job);
        }
        Chat { file, dir: data_dir.join("general-chat"), saved: Mutex::new(saved), now: Default::default(), views: Default::default() }
    }

    fn store(&self, s: &Saved) {
        let done = serde_json::to_vec(s).map_err(|e| e.to_string()).and_then(|b| write_atomic(&self.file, &b).map_err(|e| e.to_string()));
        if let Err(e) = done {
            crate::util::log(format!("Could not save the chat: {e}"));
        }
    }

    pub fn view(&self, app: &AppHandle) -> ChatView {
        let speech = app.state::<Speech>().view();
        let s = lock(&self.saved);
        let n = lock(&self.now);
        let place = |p: &Path| NotesPlace { path: p.display().to_string(), name: folder_name(p), obsidian: notebook::is_obsidian(p) };
        let root = PathBuf::from(&s.place);
        ChatView {
            n: self.views.fetch_add(1, Ordering::Relaxed),
            place: (!s.place.is_empty() && root.is_dir()).then(|| place(&root)),
            found: notebook::obsidian_vaults().iter().map(|p| place(p)).collect(),
            messages: s.messages.clone(),
            doubts: s.doubts.clone(),
            ending: s.ending,
            busy: n.busy,
            partial: n.partial.clone(),
            step: n.step.clone(),
            queued: (s.queue.len() as u32).saturating_sub(u32::from(n.busy)),
            waiting: s.waiting.len() as u32,
            open: s.messages.iter().any(|m| m.id > s.ended && !m.undone && !m.changes.is_empty()),
            speech,
        }
    }

    pub fn push(&self, app: &AppHandle) {
        let _ = ChatEvent(self.view(app)).emit(app);
    }

    fn edit<T>(&self, f: impl FnOnce(&mut Saved) -> Result<T>) -> Result<T> {
        let mut s = lock(&self.saved);
        let r = f(&mut s)?;
        self.store(&s);
        Ok(r)
    }

    // ---------- where the notes are ----------

    fn root(&self) -> Result<PathBuf> {
        let p = PathBuf::from(&lock(&self.saved).place);
        if p.as_os_str().is_empty() {
            crate::bail!("{}", tr("To keep notes, choose first where, in Settings › Chat", "Para guardar notas, elige antes dónde, en Ajustes › Chat"));
        }
        if !p.is_dir() {
            let why = tr("The folder of your notes is not there. Choose it in Settings › Chat", "La carpeta de tus notas no está. Elígela en Ajustes › Chat");
            crate::bail!("{why}: {}", p.display());
        }
        Ok(p)
    }

    /// Keeps the notes in `path` from now on.
    pub fn set_place(&self, path: &Path) -> Result<()> {
        if !path.is_dir() || path.parent().is_none() {
            crate::bail!("{}", tr("Choose a folder", "Elige una carpeta"));
        }
        let path = path.display().to_string();
        self.edit(|s| {
            if s.place != path {
                if !s.queue.is_empty() {
                    crate::bail!("{}", tr("Wait until the chat has answered", "Espera a que el chat termine de responder"));
                }
                // What is waiting belongs to the notes of the other folder.
                s.undo.clear();
                s.messages.iter_mut().for_each(|m| m.can_undo = false);
                s.place = path;
            }
            Ok(())
        })
    }

    /// Makes a folder for the notes in `documents` and keeps them there.
    pub fn new_place(&self, documents: &Path) -> Result<()> {
        let dir = documents.join(tr("Notes", "Notas"));
        std::fs::create_dir_all(&dir)?;
        self.set_place(&dir)
    }

    /// Opens a note where it is read: in Obsidian if it is one of its folders, otherwise with
    /// the program Windows has for it.
    pub fn open_note(&self, rel: &str) -> Result<()> {
        let root = self.root()?;
        let target = if rel.is_empty() {
            root.clone()
        } else {
            notebook::place(&root, rel).map(|p| p.0).filter(|p| p.is_file()).ok_or(tr("That note is no longer there", "Esa nota ya no está ahí"))?
        };
        if notebook::is_obsidian(&root) {
            let url: String =
                target.to_string_lossy().bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
            hidden(Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", &format!("obsidian://open?path={url}")])).spawn()?;
        } else {
            Command::new("explorer.exe").arg(target).spawn()?;
        }
        Ok(())
    }

    // ---------- what the user does ----------

    pub fn send(&self, app: &AppHandle, by: ChatBy, text: &str) -> Result<()> {
        let text = text.trim();
        if text.is_empty() || text.len() > MAX_TEXT {
            crate::bail!("{}", if text.is_empty() { tr("Write something", "Escribe algo") } else { tr("The message is too long", "El mensaje es demasiado largo") });
        }
        self.add(app, by, Work::Message(text.into()), text.into())
    }

    /// Recordings to turn into text and file what they say.
    pub fn audio(&self, app: &AppHandle, by: ChatBy, files: Vec<PathBuf>) -> Result<()> {
        self.root()?;
        let files: Vec<PathBuf> = files.into_iter().filter(|f| is_audio(f) && f.is_file()).collect();
        if files.is_empty() {
            crate::bail!("{}", tr("That is not a recording Vértice can read", "Eso no es una grabación que Vértice pueda leer"));
        }
        if !app.state::<Speech>().ready() {
            return self.edit(|s| {
                for f in files {
                    if !s.waiting.iter().any(|w| w.1 == f) {
                        s.waiting.push((by.clone(), f));
                    }
                }
                Ok(())
            });
        }
        for f in files {
            let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            self.add(app, by.clone(), Work::Audio(f), format!("🎙 {name}"))?;
        }
        Ok(())
    }

    /// There is something to transcribe with: the recordings that were waiting go on.
    pub fn go_on(&self, app: &AppHandle) -> Result<()> {
        for (by, file) in self.edit(|s| Ok(std::mem::take(&mut s.waiting)))? {
            // It may have been deleted meanwhile.
            if let Err(e) = self.audio(app, by, vec![file.clone()]) {
                crate::util::log(format!("Chat: {}: {}", file.display(), e.0));
            }
        }
        Ok(())
    }

    /// Forgets the recordings that were waiting.
    pub fn drop_waiting(&self) -> Result<()> {
        self.edit(|s| {
            s.waiting.clear();
            Ok(())
        })
    }

    /// The user is done: what was not clear is asked and, when nothing is left, it says what
    /// was filed.
    pub fn finish(&self) -> Result<()> {
        self.edit(|s| {
            s.finish();
            s.settle();
            Ok(())
        })
    }

    /// What the user answers to the questions kept for the end. An empty answer drops the note;
    /// `leave`: the ones without an answer stay for another time.
    pub fn answer(&self, app: &AppHandle, by: ChatBy, answers: Vec<ChatAnswer>, leave: bool) -> Result<()> {
        let kept: Vec<(ChatDoubt, String)> = self.edit(|s| {
            let given: Vec<(ChatDoubt, String)> = answers.iter().filter_map(|a| s.doubts.iter().find(|d| d.id == a.id).map(|d| (d.clone(), a.text.trim().to_string()))).collect();
            s.doubts.retain(|d| !given.iter().any(|g| g.0.id == d.id));
            if leave {
                s.doubts.iter_mut().for_each(|d| d.left = true);
            }
            let kept: Vec<_> = given.into_iter().filter(|g| !g.1.is_empty()).collect();
            if kept.is_empty() {
                s.settle();
            }
            Ok(kept)
        })?;
        // Each one goes with the notes of its day: a recording may be of another.
        let mut days: Vec<&str> = kept.iter().map(|k| k.0.day.as_str()).collect();
        days.sort_unstable();
        days.dedup();
        for day in days {
            let list: Vec<_> = kept.iter().filter(|k| k.0.day == day).cloned().collect();
            let text = list.iter().map(|(d, a)| format!("{}\n→ {a}", d.note)).collect::<Vec<_>>().join("\n\n");
            self.add(app, by.clone(), Work::Answers(list), text)?;
        }
        Ok(())
    }

    fn add(&self, app: &AppHandle, by: ChatBy, work: Work, shown: String) -> Result<()> {
        if !by.model.is_empty() && !cli::valid_model(&by.model) {
            crate::bail!("{}", tr("Unknown model", "Modelo desconocido"));
        }
        self.edit(|s| {
            let message = s.push(ChatRole::User, shown).id;
            let asked = s.ending;
            // Something else to see to; the answers to the questions are part of finishing.
            s.ending &= matches!(work, Work::Answers(_));
            s.queue.push_back(Job { by, work, message, asked });
            Ok(())
        })?;
        self.wake(app);
        Ok(())
    }

    /// Tries again what failed, with who answers now.
    pub fn retry(&self, app: &AppHandle, by: ChatBy, id: i64) -> Result<()> {
        self.edit(|s| {
            let Some(i) = s.failed.iter().position(|f| f.0 == id) else { return Ok(()) };
            let (_, job) = s.failed.remove(i);
            s.messages.retain(|m| m.id != id);
            s.queue.push_back(Job { by, ..job });
            Ok(())
        })?;
        self.wake(app);
        Ok(())
    }

    /// Stops what is being done; it can be tried again.
    pub fn stop(&self) {
        let mut n = lock(&self.now);
        if n.busy {
            n.stopped = true;
            if n.pid != 0 {
                kill_tree(n.pid);
            }
        }
    }

    /// Leaves the notes as they were before the changes of a message.
    pub fn undo(&self, id: i64) -> Result<()> {
        let root = self.root()?;
        self.edit(|s| {
            let Some(i) = s.undo.iter().position(|u| u.id == id) else { crate::bail!("{}", tr("It can no longer be undone", "Ya no se puede deshacer")) };
            filing::put_back(&root, &s.undo[i].files)?;
            let undone = s.undo.remove(i);
            if let Some(m) = s.messages.iter_mut().find(|m| m.id == id) {
                (m.can_undo, m.undone) = (false, true);
                let at = chrono::DateTime::from_timestamp_millis(m.at).map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default();
                if let Some(day) = parse_day(&undone.day) {
                    let _ = filing::add_to_log(&root, day, &format!("_{} {at}._\n", tr("Undone: what was filed at", "Deshecho: lo que se acomodó a las")));
                }
            }
            Ok(())
        })
    }

    /// Clears the conversation. The notes stay where they are, and so do the questions.
    pub fn clear(&self) -> Result<()> {
        self.edit(|s| {
            if !s.queue.is_empty() {
                crate::bail!("{}", tr("Wait until the chat has answered", "Espera a que el chat termine de responder"));
            }
            s.messages.clear();
            s.failed.clear();
            s.undo.clear();
            s.ending = false;
            Ok(())
        })
    }

    // ---------- answering ----------

    fn stopped(&self) -> bool {
        lock(&self.now).stopped
    }

    fn step(&self, app: &AppHandle, kind: StepKind, detail: String) {
        let step = Some(ChatStep { kind, detail });
        let partial = {
            let mut n = lock(&self.now);
            n.step.clone_from(&step);
            n.partial.clone()
        };
        let _ = ChatLive { partial, step }.emit(app);
    }

    /// Starts the work if nobody is at it.
    fn wake(&self, app: &AppHandle) {
        let mut n = lock(&self.now);
        if !n.busy {
            *n = Now { busy: true, ..Default::default() };
            let app = app.clone();
            std::thread::spawn(move || app.state::<Chat>().work(&app));
        }
        drop(n);
        self.push(app);
    }

    fn work(&self, app: &AppHandle) {
        loop {
            // Messages sent one after another are answered together.
            let (jobs, job) = {
                let s = lock(&self.saved);
                let Some(first) = s.queue.front().cloned() else {
                    // With both locks: a message sent right now either is seen here or finds nobody at work.
                    *lock(&self.now) = Now::default();
                    break;
                };
                let mut n = 1;
                let mut job = first;
                if let Work::Message(text) = &mut job.work {
                    for next in s.queue.iter().skip(1) {
                        match &next.work {
                            Work::Message(more) if next.by == job.by => {
                                *text += &format!("\n\n{more}");
                                job.asked |= next.asked;
                            }
                            _ => break,
                        }
                        n += 1;
                    }
                }
                (n, job)
            };
            *lock(&self.now) = Now { busy: true, ..Default::default() };
            self.push(app);
            let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.run(app, &job))).unwrap_or_else(|_| Err("panic".into()));
            let (stopped, partial) = {
                let n = lock(&self.now);
                (n.stopped, n.partial.clone())
            };
            let _ = self.edit(|s| {
                s.queue.drain(..jobs.min(s.queue.len()));
                if let Err(e) = done {
                    if stopped {
                        if partial.is_empty() {
                            s.fail(tr("Stopped.", "Detenido.").into(), job);
                        } else {
                            s.push(ChatRole::Agent, partial).stopped = true;
                        }
                    } else {
                        crate::util::log(format!("Chat with {}: {}", job.by.agent.name(), cut(&e.0, 300)));
                        // The errors about what is set up there say so.
                        let settings = e.0.contains("› Chat");
                        s.fail(e.0, job).settings = settings;
                    }
                }
                s.settle();
                Ok(())
            });
        }
        self.push(app);
    }

    fn run(&self, app: &AppHandle, job: &Job) -> Result<()> {
        match &job.work {
            Work::Message(text) => self.reply(app, job, text, text, None, None),
            Work::Answers(list) => {
                let what = list.iter().map(|(d, a)| format!("Note: {}\nYou asked: {}\nThe user answers: {a}", d.note, d.question)).collect::<Vec<_>>().join("\n\n");
                let said = list.iter().map(|(d, a)| format!("{} → {a}", d.note)).collect::<Vec<_>>().join("\n");
                self.reply(app, job, &what, &said, list.first().and_then(|l| parse_day(&l.0.day)), None)
            }
            Work::Audio(audio) => self.listen(app, job, audio),
        }
    }

    /// Where the tool runs: an empty folder, with the account chosen for the chat.
    fn place(&self, app: &AppHandle, by: &ChatBy, projects: &[Project]) -> Result<Place> {
        std::fs::create_dir_all(&self.dir)?;
        // Antigravity has one login per Windows user.
        let id = if by.agent == ChatAgent::Gemini { "" } else { &by.account };
        let (_, vars) = lock(&app.state::<Arc<Core>>().folders).account_env(id)?;
        let mut extra: Vec<PathBuf> = projects.iter().flat_map(|p| &p.dirs).cloned().collect();
        extra.sort();
        extra.dedup();
        Ok(Place { dir: self.dir.clone(), extra, vars })
    }

    /// What goes with a message about the projects it names and the agents.
    fn context(&self, projects: &[Project], text: &str, last: &str) -> String {
        // "And where is it used?" is about the project of the message before.
        let asks = text.contains(['?', '¿']);
        let mut named = context::named(projects, text, 2);
        if named.is_empty() && asks {
            named = context::named(projects, last, 1);
        }
        let mut s: String = named.iter().map(|p| context::map(p, MAPS_MAX / named.len())).collect();
        if context::about_agents(text) || (asks && context::about_agents(last)) {
            s += &context::agents_now(projects, &self.dir, SYSTEM);
        }
        s
    }

    /// Asks the agent, shows its answer and files what it says.
    fn reply(&self, app: &AppHandle, job: &Job, what: &str, said: &str, day: Option<NaiveDate>, audio: Option<(&str, &str)>) -> Result<()> {
        let root = self.root();
        // Only a message may have nothing to file.
        let message = matches!(job.work, Work::Message(_));
        if !message {
            root.as_ref().map_err(|e| e.0.clone())?;
        }
        if !message {
            self.step(app, StepKind::Filing, String::new());
        }
        let begun = Instant::now();
        let notes = root.as_ref().ok().map(|r| notebook::read(r));
        let projects = lock(&app.state::<Arc<Core>>().folders).projects();
        let (before, about, last, pending) = {
            let s = lock(&self.saved);
            (s.before(job.message), s.about(job.message), s.last_said(job.message).to_string(), s.doubts.clone())
        };
        let context = if message { self.context(&projects, what, &last) } else { String::new() };
        let machine = app.state::<Speech>().describe();
        let input = Prompt {
            notes: notes.as_deref(),
            projects: &projects,
            context: &context,
            machine: &machine,
            before: &before,
            about: &about,
            pending: &pending,
            day,
            today: today(),
            what,
            audio: audio.is_some(),
        }
        .text();
        let place = self.place(app, &job.by, &projects)?;
        let ask = cli::Ask { agent: job.by.agent, place: &place, model: &job.by.model, system: SYSTEM, input: &input, tools: audio.is_none() };
        let ready = begun.elapsed();
        let mut answer = (String::new(), None);
        for _ in 0..2 {
            let begun = Instant::now();
            let text = cli::ask(&ask, &mut |l| self.follow(app, l))?;
            lock(&self.now).pid = 0;
            crate::util::log(format!(
                "Chat: {} answered in {:.1} s ({} KB sent, ready in {} ms)",
                job.by.agent.name(),
                begun.elapsed().as_secs_f64(),
                input.len() / 1024,
                ready.as_millis()
            ));
            if self.stopped() {
                crate::bail!("stopped");
            }
            answer = filing::read_answer(&text);
            if message && answer.1.is_none() || matches!(answer.1, Some(Ok(_))) {
                break;
            }
            crate::util::log(format!("Chat: {} did not say what to file", job.by.agent.name()));
        }
        let (reply, plan) = answer;
        let Some(plan) = plan else {
            if message {
                return self.edit(|s| {
                    s.push(ChatRole::Agent, reply);
                    Ok(())
                });
            }
            crate::bail!("{}", tr("The agent did not say what to file. Try again.", "El agente no dijo qué acomodar. Vuelve a intentarlo."));
        };
        let mut plan = plan?;
        let Ok(root) = root else {
            // What was asked is answered; what was to be kept waits for somewhere to keep it.
            if !reply.is_empty() {
                self.edit(|s| {
                    s.push(ChatRole::Agent, reply);
                    Ok(())
                })?;
            }
            return Err(root.err().unwrap_or_else(|| "".into()));
        };

        let day = parse_day(&plan.date).filter(|_| message).or(day).unwrap_or_else(today);
        // The notes may have changed while it was thinking.
        let notes = notebook::read(&root);
        let mut done = filing::apply(&root, &notes, &plan.changes, day, &projects);
        plan.doubts.append(&mut done.doubts);
        // By their number in the list the agent was given.
        let answered: Vec<i64> = plan.answered.iter().filter_map(|n| pending.get(n.checked_sub(1)?)).map(|d| d.id).collect();
        // What is already waiting for an answer is not asked twice.
        let waits = |q: &str| pending.iter().any(|p| !answered.contains(&p.id) && notebook::fold(&p.question) == notebook::fold(q));
        plan.doubts.retain(|d| !(d.question.trim().is_empty() && d.note.trim().is_empty() || waits(&d.question)));
        if let Some((folder, name)) = audio.filter(|_| !plan.summary.trim().is_empty()) {
            if let Some((change, touched)) = filing::write_summary(&root, folder, name, &plan.summary, day)? {
                done.changes.insert(0, change);
                done.touched.push(touched);
            }
        }
        let known: Vec<NoteKnown> = plan
            .known
            .into_iter()
            .filter(|k| !k.text.trim().is_empty())
            .map(|k| NoteKnown { file: notebook::find(&notes, &k.file).map_or(k.file, |n| n.path.clone()), text: k.text, done: k.done })
            .collect();
        let filed = !(done.changes.is_empty() && known.is_empty() && plan.doubts.is_empty());
        if filed {
            if let Err(e) = filing::write_log(&root, day, said, &done.changes, &known, &plan.doubts) {
                crate::util::log(format!("Chat: could not write the record of the notes: {}", e.0));
            }
        }
        self.edit(|s| {
            s.doubts.retain(|d| !answered.contains(&d.id));
            let doubts = plan.doubts.len() as u32;
            for d in plan.doubts {
                let id = s.next();
                s.doubts.push(ChatDoubt {
                    id,
                    note: d.note,
                    question: d.question,
                    options: d.options.into_iter().filter(|o| !o.trim().is_empty()).take(4).collect(),
                    day: day.to_string(),
                    left: false,
                });
            }
            if plan.end {
                s.finish();
            } else if job.asked && !answered.is_empty() {
                s.ending = true;
            }
            if !filed && reply.is_empty() && s.ending {
                return Ok(()); // what it says next is the end
            }
            let m = s.push(ChatRole::Agent, if filed || !reply.is_empty() { reply } else { tr("There was nothing to file.", "No había nada que acomodar.").into() });
            m.changes = done.changes;
            m.known = known;
            m.doubts = doubts;
            m.can_undo = !done.touched.is_empty();
            if m.can_undo {
                let id = m.id;
                s.undo.push(Undo { id, day: day.to_string(), files: done.touched });
                while s.undo.len() > MAX_UNDO {
                    let old = s.undo.remove(0).id;
                    s.messages.iter_mut().filter(|m| m.id == old).for_each(|m| m.can_undo = false);
                }
            }
            Ok(())
        })
    }

    /// Keeps how the answer is going and tells the page.
    fn follow(&self, app: &AppHandle, live: Live) {
        static LAST: Mutex<Option<Instant>> = Mutex::new(None);
        let mut n = lock(&self.now);
        let mut now = false;
        match live {
            Live::Started(pid) => {
                n.pid = pid;
                // It was stopped before there was anything to stop.
                if n.stopped {
                    kill_tree(pid);
                }
                return;
            }
            Live::Text(t) => {
                let (said, filing) = filing::readable(t);
                n.partial = said.to_string();
                if filing && n.step.as_ref().is_none_or(|s| s.kind != StepKind::Filing) {
                    n.step = Some(ChatStep { kind: StepKind::Filing, detail: String::new() });
                    now = true;
                }
            }
            Live::Step(s) => {
                n.step = Some(s);
                now = true;
            }
        }
        let mut last = lock(&LAST);
        if now || last.is_none_or(|l| l.elapsed() >= EMIT_EVERY) {
            *last = Some(Instant::now());
            let e = ChatLive { partial: n.partial.clone(), step: n.step.clone() };
            drop(n);
            let _ = e.emit(app);
        }
    }

    /// A recording: its text goes with the notes of its day, and what it says, where it belongs.
    fn listen(&self, app: &AppHandle, job: &Job, audio: &Path) -> Result<()> {
        let root = &self.root()?;
        let speech = app.state::<Speech>();
        if !speech.ready() {
            crate::bail!(
                "{}",
                tr(
                    "To transcribe recordings, install one of the options first, in Settings › Chat.",
                    "Para transcribir grabaciones, instala antes una de las opciones, en Ajustes › Chat."
                )
            );
        }
        let day = filing::day_of(audio).unwrap_or_else(today);
        let notes = notebook::read(root);
        let name = filing::file_name(audio);
        let folder = format!("{}/{}", filing::meetings_folder(&notes), shown(day));
        let Some((file, _)) = notebook::place(root, &format!("{folder}/{} - {name}.md", tr("Transcript", "Transcripción"))) else {
            crate::bail!("{}: {name}", tr("Not a valid name", "No es un nombre válido"))
        };
        let source = audio.display().to_string();
        // Already done, and only the rest failed: it is not done twice.
        let ready = raw(&file).filter(|t| t.contains(&source)).and_then(|t| t.split_once("\n---\n").map(|x| x.1.trim().to_string()));
        let text = match ready {
            Some(t) => t,
            None => {
                let doing = |pct: f64| self.step(app, StepKind::Hearing, format!("{:.0} %", pct * 100.0));
                doing(0.0);
                let last = std::cell::Cell::new(0);
                let t = speech.transcribe(audio, &notebook::names(&notes, 220), &|pid| self.follow(app, Live::Started(pid)), &|p| {
                    if (p * 100.0) as i32 > last.get() {
                        last.set((p * 100.0) as i32);
                        doing(p);
                    }
                });
                lock(&self.now).pid = 0;
                if self.stopped() {
                    crate::bail!("stopped");
                }
                let t = t?;
                let text = filing::paragraphs(&t);
                if text.trim().is_empty() {
                    crate::bail!("{}", tr("No words were heard in the recording", "No se oyeron palabras en la grabación"));
                }
                write_atomic(&file, filing::transcript(&name, day, t.seconds, &source, &text).as_bytes())?;
                text
            }
        };
        self.reply(app, job, &text, &format!("🎙 {name}"), Some(day), Some((&folder, &name)))
    }
}

// ---------------- links ----------------

/// Opens a web address of an answer in the browser. Nothing else: an answer can be made to
/// say anything by the files it read.
pub fn open_link(url: &str) -> Result<()> {
    static WEB: OnceLock<regex_lite::Regex> = OnceLock::new();
    let web = WEB.get_or_init(|| regex_lite::Regex::new(r#"^https?://[^\s"'<>\\^`{|}]+$"#).expect("valid regex"));
    if url.len() > 2000 || !web.is_match(url) {
        crate::bail!("{}", tr("That is not a web address", "Eso no es una dirección web"));
    }
    hidden(Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", url])).spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filing::ChangeKind;

    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 22).unwrap()
    }

    fn doubt(id: i64) -> ChatDoubt {
        ChatDoubt { id, note: format!("note {id}"), question: "Where?".into(), options: Vec::new(), day: day().to_string(), left: false }
    }

    fn change(text: &str) -> NoteChange {
        NoteChange { kind: ChangeKind::Added, file: "Tasks.md".into(), text: text.into(), project: String::new() }
    }

    fn job(text: &str) -> Job {
        let by = ChatBy { agent: ChatAgent::Claude, account: String::new(), model: String::new() };
        Job { by, work: Work::Message(text.into()), message: 1, asked: false }
    }

    #[test]
    fn a_message_goes_with_all_it_needs() {
        let notes = [Note { path: "Tasks.md".into(), text: "# Tasks\n\n- [ ] Call Ana\n".into(), at: 0 }];
        let projects = [Project { name: "Shop".into(), dirs: vec![r"C:\shop".into(), r"D:\lib".into()], parts: vec![r"C:\shop\till".into()] }];
        let prompt = |notes, day, audio| {
            let context = "<project_map of=\"Shop\">\n</project_map>\n";
            Prompt {
                notes,
                projects: &projects,
                context,
                machine: "Computer: x\n",
                before: "User: hi\n",
                about: "hi",
                pending: &[doubt(7)],
                day,
                today: self::day(),
                what: "pay tomorrow",
                audio,
            }
            .text()
        };
        let s = prompt(Some(&notes[..]), None, false);
        for part in [
            "<note path=\"Tasks.md\">",
            "- [ ] Call Ana",
            "Shop: C:\\shop; D:\\lib\n  - till: C:\\shop\\till\n",
            "<project_map of=\"Shop\">",
            "User: hi",
            "1. note 7 — Where?",
            &format!("Today is {} {}.", weekday(day()), shown(day())),
            &shown(day() + Duration::days(7)),
            "<message>\npay tomorrow\n</message>",
            rules_note(),
        ] {
            assert!(s.contains(part), "{part}");
        }
        for not in ["transcript of a recording", "{rules}", "{date_format}", "has not said yet", "count from it"] {
            assert!(!s.contains(not), "{not}");
        }
        // A recording of another day, and no folder for the notes.
        let s = prompt(Some(&notes[..]), day().pred_opt(), true);
        assert!(s.contains("transcript of a recording") && s.contains("<transcript>\npay") && s.contains("count from it. The days after: "));
        assert!(prompt(None, None, false).contains("has not said yet"));
        assert!(prompt(Some(&[]), None, false).contains("there are no notes yet"));
    }

    /// It travels as an argument, and a .cmd cannot take more.
    #[test]
    fn what_it_is_told_first_fits_a_cmd_file() {
        assert!(!SYSTEM.contains(['"', '\n', '\r']));
    }

    #[test]
    fn what_is_being_answered_is_not_told_as_done() {
        let mut s = Saved::default();
        let ids: Vec<i64> = ["first", "second", "third"].map(|t| s.push(ChatRole::User, t.into()).id).into();
        s.push(ChatRole::Agent, "It is so.".into()).changes = vec![change("- [ ] first")];
        s.push(ChatRole::Error, "no".into());
        s.push(ChatRole::Agent, String::new()).undone = true;
        assert_eq!(s.before(ids[1]), "User: first\nYou: It is so.\nFiled in Tasks.md: - [ ] first\nYou filed something that the user has undone.\n");
        assert_eq!((s.last_said(ids[1]), s.last_said(ids[0])), ("first", ""));
        assert_eq!((s.about(ids[1]).as_str(), s.about(s.last_id + 1).contains("Tasks.md - [ ] first"), s.about(s.last_id + 1).contains("It is so")), ("first", true, false));
        for _ in 0..30 {
            s.push(ChatRole::Agent, "x".repeat(9000));
        }
        assert!(s.before(ids[2]).len() < BEFORE_MAX);
    }

    #[test]
    fn it_ends_when_there_is_nothing_left_to_ask() {
        let mut s = Saved { doubts: vec![doubt(1), doubt(2)], ..Default::default() };
        s.push(ChatRole::Agent, String::new()).changes = vec![change("a"), change("b")];
        s.settle();
        assert_eq!(s.messages.len(), 1, "nobody finished");
        s.finish();
        s.settle();
        assert!(s.ending && s.messages.len() == 1, "there are questions");
        s.doubts.remove(0);
        s.doubts[0].left = true;
        s.queue.push_back(job("more"));
        s.settle();
        assert!(s.ending, "the answer is being filed");
        s.queue.clear();
        s.settle();
        assert!(!s.ending && s.messages[1].text.contains('2') && s.messages[1].text.contains(": 1."), "{}", s.messages[1].text);
        assert_eq!(s.ended, s.messages[1].id);
        // What was left is asked the next time, and what failed is seen to first.
        s.finish();
        assert!(!s.doubts[0].left);
        s.doubts.clear();
        s.fail("no".into(), job("x"));
        s.settle();
        assert!(!s.ending && s.messages.len() == 3);
    }

    #[test]
    fn what_was_left_undone_is_offered_again() {
        let dir = std::env::temp_dir().join(format!("vertice-chat-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Saved::default();
        s.queue.push_back(job("buy milk"));
        std::fs::write(dir.join("chat.json"), serde_json::to_vec(&s).unwrap()).unwrap();
        let c = Chat::load(&dir);
        {
            let s = lock(&c.saved);
            assert!(s.queue.is_empty() && s.failed.len() == 1 && s.messages[0].can_retry);
            assert_eq!(s.failed[0].1.work, Work::Message("buy milk".into()));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_web_links_open() {
        for bad in ["file:///C:/Windows/System32/calc.exe", "calc.exe", "https://a.b/\" & calc", "javascript:alert(1)", "https://", "ms-settings:"] {
            assert!(open_link(bad).is_err(), "{bad}");
        }
    }
}
