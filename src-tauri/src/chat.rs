//! The chat: one conversation where the user writes whatever comes up, and the agent works out
//! what it is (a question, something to keep in the notes, both) and which project it is about.
//!
//! Every message is one run of the chosen tool (cli.rs), which can read the added projects and, in
//! the mode the user chooses (permit.rs), run commands and change them: what has to be asked is
//! shown in the window and waits there for an answer. What it needs goes with the message: the notes (notebook.rs), the project it
//! names and what the agents are doing (context.rs), and the last messages. Nothing is resumed,
//! so any message may be answered by another agent, model or account. The answer ends, if there
//! is something to keep, with the list of changes to the notes, which Vértice makes (filing.rs).
//!
//! What cannot be placed with confidence is not guessed: it becomes a question, kept until the
//! user finishes. Messages can be sent while the ones before are being answered.
//!
//! An answer with things to go through stays in view when the user replies to it, and its lines
//! change where they are as they are talked about (pinned.rs).
//!
//! What the user wants to be reminded of, or to have looked at later, goes to the agenda
//! (agenda.rs). At its time a planned task is asked here by itself: it only reads, and its answer
//! stays in the conversation. When an answer arrives and the chat is not on the screen, a notice
//! tells it.
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Instant;

use base64::Engine;
use chrono::{Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tauri_specta::Event;

use crate::activity;
use crate::agenda::{self, Agenda, AgendaChange, AgendaDid, AgendaDue, AgendaItem, AgendaKind};
use crate::cli::{self, hidden, kill_tree, ChatAgent, ChatStep, Live, Place, StepKind};
use crate::context;
use crate::engine::{lock, Core};
use crate::filing::{self, log_folder, parse_day, raw, rules_note, shown, weekday, NoteChange, NoteKnown, Touched};
use crate::folders::{folder_name, Project};
use crate::i18n::{es, tr};
use crate::machine;
use crate::notebook::{self, Note};
use crate::permit::{self, ChatMode, ChatPermit, PermitAnswer};
use crate::pinned::{self, Arranged, ChatLine, LineMark, LineState};
use crate::repos;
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
/// Images of one message, and the size of each.
const MAX_IMAGES: usize = 6;
const IMAGE_MAX: usize = 10 << 20;
/// What is said to the microphone: a few minutes take a small part of it.
const DICTATED_MAX: usize = 20 << 20;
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
    /// The lines of an earlier answer that the user replies to, one on each.
    #[serde(default)]
    pub quote: String,
    /// The images the user pasted, by their file (see `Chat::image`).
    #[serde(default)]
    pub images: Vec<String>,
    /// What has become of its lines since; of each one, the last counts.
    #[serde(default)]
    pub marks: Vec<LineMark>,
    /// Its text with the lines where they go now, if any has moved. Only for the page.
    #[serde(default)]
    pub now: Option<Arranged>,
    /// What it did in the agenda.
    #[serde(default)]
    pub agenda: Vec<AgendaChange>,
    /// Nobody wrote it: it was in the agenda and its time came.
    #[serde(default)]
    pub planned: Option<AgendaKind>,
}

/// The answer that stays in view.
#[derive(Serialize, Clone, Debug, specta::Type)]
pub struct ChatPin {
    pub id: i64,
    /// The lines whose reply is waiting or being answered.
    pub waiting: Vec<u32>,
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
    /// The main folders of the notes, to work with one of them.
    pub areas: Vec<String>,
    pub messages: Vec<ChatMessage>,
    pub pin: Option<ChatPin>,
    pub doubts: Vec<ChatDoubt>,
    /// The user is finishing: it is time to ask what was left.
    pub ending: bool,
    pub busy: bool,
    /// The answer so far and what the agent is doing, while busy.
    pub partial: String,
    pub step: Option<ChatStep>,
    /// What it asks for before going on.
    pub permit: Option<ChatPermit>,
    /// Waiting for their turn.
    pub queued: u32,
    /// Recordings waiting for something to transcribe them with.
    pub waiting: u32,
    /// Something was filed since the user last finished.
    pub open: bool,
    pub speech: SpeechView,
    /// What is planned, the first one first.
    pub agenda: Vec<AgendaItem>,
    /// The reminders that have rung and are still to be done.
    pub due: Vec<AgendaDue>,
}

/// A note in the list of the chat window.
#[derive(Serialize, Clone, Debug, PartialEq, specta::Type)]
pub struct NoteItem {
    /// Path inside the folder of the notes.
    pub path: String,
    /// When it was last changed.
    #[specta(type = specta_typescript::Number)]
    pub at: i64,
    /// The app writes it by itself: the log of a session.
    pub log: bool,
}

/// A note, to read it and change it in the chat window.
#[derive(Serialize, Clone, Debug, PartialEq, specta::Type)]
pub struct NoteText {
    /// Path inside the folder of the notes.
    pub path: String,
    pub text: String,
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

/// What the user is working with: a company, their own things... as they group their projects in
/// the app or the main folders of their notes. Everything is about it until they choose another.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, specta::Type)]
pub struct ChatArea {
    pub name: String,
    /// The paths of its projects; none if there is no such group in the app.
    pub projects: Vec<String>,
}

/// Who answers, and about what.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, specta::Type)]
pub struct ChatBy {
    pub agent: ChatAgent,
    pub account: String,
    /// "" = the tool's own.
    pub model: String,
    /// None: everything.
    #[serde(default)]
    pub area: Option<ChatArea>,
    #[serde(default)]
    pub mode: ChatMode,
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
    /// From the agenda, with what the user asked for if it is not one of the summaries.
    Planned(AgendaKind, String),
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Job {
    by: ChatBy,
    work: Work,
    /// The message with what the user wrote.
    message: i64,
    /// It was written with the questions of the end on screen: it may answer them.
    asked: bool,
    /// The lines of earlier answers it replies to.
    #[serde(default)]
    lines: Vec<ChatLine>,
    #[serde(default)]
    images: Vec<String>,
}

/// What the user says, as it is shown.
#[derive(Default)]
struct Said {
    text: String,
    lines: Vec<ChatLine>,
    quote: String,
    /// Each with the name of its file.
    images: Vec<(String, Vec<u8>)>,
}

/// How to take back the changes of a message.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct Undo {
    id: i64,
    /// Day of the notes, whose record says it was undone.
    day: String,
    files: Vec<Touched>,
    /// What it changed in the agenda, as it was.
    #[serde(default)]
    agenda: Vec<agenda::Before>,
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
    /// The answer in view, 0 for none, and the last one the user took away: it does not come
    /// back on its own.
    pinned: i64,
    unpinned: i64,
    /// The user put it there: only they take it away.
    by_hand: bool,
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
    permit: Option<ChatPermit>,
    permitted: Option<PermitAnswer>,
    /// The user allows whatever is left of this answer.
    all: bool,
}

pub struct Chat {
    file: PathBuf,
    /// Where the tools run: an empty folder.
    dir: PathBuf,
    /// The images of the messages.
    images: PathBuf,
    saved: Mutex<Saved>,
    now: Mutex<Now>,
    /// The user has answered what the agent asked for, or stopped it.
    told: Condvar,
    views: AtomicI64,
}

// ---------------- what the agent is told ----------------

const SYSTEM: &str = "You are the assistant behind a small chat window on the desktop. The user writes there whatever comes up: notes to keep, questions about their projects, their notes or their agents, or about anything else. You work out which it is and which project it is about, and give what is asked. You can read and search but not change anything: the app files the notes the way your answer says.";

/// When it may do things. It begins the same: that tells its questions from the user's own work.
const SYSTEM_ACT: &str = "You are the assistant behind a small chat window on the desktop. The user writes there whatever comes up: things to do on this computer or in their projects, notes to keep, questions about their projects, their notes or their agents, or about anything else. You work out which it is and which project it is about, and do or give what is asked. You can read, search, run commands and change files: the app asks the user when it has to. It also files the notes, the way your answer says.";

const RULES: &str = r#"How to answer the message at the end.

Work out by yourself what it is; one message may be several things, each treated in its own way. Never ask whether it is a note or a question, or which project it is about, when the message, the conversation, the notes or the list of projects tell it.
A message that goes on from the ones before keeps their limits: if they had asked for one company, one project or one day only, so does "now number them".
- Something they want to know: answer it in Markdown, short and direct, in the language of the user. About a project, look at its files before answering: go straight to the ones that matter with its map, if it is above, and name them by their path inside the project. The folders you have are the ones in <projects>, with all that is inside them. When answering needs the files of a project or repository that is not there, neither in the list nor, after looking for a folder with its name (**/name/**), inside the ones listed, say in one line, in the language of the user, that it is not assigned to Vértice ("X no está asignado a Vértice"), and nothing else about it: not that you have no access to their folders, nor that it is not on their computer, which you cannot know. What the notes say of it you still answer. About the notes (what is left to do, what was agreed, what there is for a day), the notes above are enough. About the agents, and about this computer (its ports, Docker, who has used a program), what is said of them above. About something recent, search the web. The rest, from what you know. Things to go through one by one (tasks, faults, options) go in a numbered list that does not start again in each section, without explaining it: they will reply by number. When the message is about points of a list you already gave (they quote them with their number, "11. ...", or say it), those numbers stay: answer each point under its own, in bold at the start ("**11.** ..."), and never number them again from 1. What has to be told apart inside one goes in bullets that start with its number ("- 11.1 ...", "- 11.2 ..."). The numbers are of the answer: they are not filed. A note is named as [[its name]], which opens it.
- Something to keep (a task, an idea, a requirement, a fault, an agreement, something that was done or has changed): file it as said below. Use no tool for it: all you need is here. {asked}
- Something to be told at a certain time, or for you to look at or tell later or every so often: it goes to the agenda, as said at the end of these rules, and not to the notes.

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

/// What to do when they ask for something to be done, in each case.
const ASKED_READ: &str = "If they ask you to change a project or run something yourself, file it as a task and say in one line that it is noted, not done: in the mode chosen at the bottom of the window you can only read, and with another one it could be done from here.";
const ASKED_ACT: &str = "If they ask you to do it yourself, now, do it as said below and do not file it.";

/// How what is for later gets to the agenda. It works without a folder for the notes.
const AGENDA: &str = r#"The agenda, the one in <agenda>, is for what has to happen at a time: a reminder rings on this computer with a notice, and what is planned for you is asked to you then, by itself, and its answer shown in the chat. Use it when the user asks to be reminded or told something ("remind me tomorrow at 15:00 that..."), or asks for something to be looked at or told later or every so often ("every Friday at 17:00 tell me which projects have changes not pushed", "a summary every morning"). Add "agenda" to the block, alone or with the rest:
<notes>{"agenda":[
  {"op":"add","kind":"remind","text":"Call Ana about the invoice","at":"YYYY-MM-DDTHH:MM","every":"once"},
  {"op":"add","kind":"do","text":"Tell me which projects have changes that are not pushed","at":"YYYY-MM-DDTHH:MM","every":"week","days":[5]},
  {"op":"change","n":2,"at":"YYYY-MM-DDTHH:MM"},
  {"op":"remove","n":3}]}</notes>
- "kind": "remind" only tells them "text", short, in their language, without the day or the hour. "do" is for what you have to find out or write then: "text" is the whole request, understandable by itself. "morning" is the summary of their day (what there is for today, what is overdue, the reminders) and "report" that of what they did in the week: when that is what they want every so often, use these, without "text".
- "at": the first time, by the clock of this computer, always after now. "In 20 minutes" counts from now. A day without an hour is at 09:00 or, if it has gone by today, one hour from now. An hour that may be of the morning or of the afternoon ("at 3") is the one that makes sense for what it is, after now. "every": "once", "day", "week" with its "days" (1 is Monday and 7 Sunday; Monday to Friday is [1,2,3,4,5]) or "month".
- "change" and "remove" take the number it has in <agenda>; of a change, say only what is different. One that has rung and is still to be done has no number: they mark it as done in the chat.
- Do it without asking when the day and the hour are clear or can be told by these rules. The app shows what was planned, with its day and hour, so do not repeat it. Never say that something is planned without the block.
- A task with a day, without asking to be told, goes to the notes as always; what they ask to be reminded of goes only to the agenda, unless they want it in both. If they ask what they have for a day, count what is in <agenda> too."#;

/// To choose the notes that go with what is planned: the ones with what there is to do.
const PLANNED_ABOUT: &str = "tasks pending today tomorrow week overdue urgent agenda plan tareas pendientes hoy mañana semana atrasado vencido urgente agenda plan";

/// Before what was planned: there is nobody to talk to.
const PLANNED: &str = r#"The message at the end was planned by the user some time ago and its time has come: it is asked by itself, with nobody in front. Do what it says now, whatever it says about when. Ask nothing, offer nothing and put nothing in "agenda" nor in "doubts"; you can only read. Begin with what matters most, in one line of 120 characters at most and without a title: it is what the notice on the screen shows. If there is nothing to tell, say it in one line."#;

const MORNING: &str = r#"The summary of the morning. What there is for today in the notes (the tasks that are of today, and those that carry its date), what is overdue, with its date, the reminders of today in <agenda> and, of <repositories>, only what was left halfway for days or fails. In short lists by company or project, the most urgent first, each thing in one line. Leave out what is done and what is for another day. No greeting and no advice. File nothing."#;

const REPORT: &str = r#"The report of what the user did this week, with what is in <activity>: by company and, inside, by project, two to four lines each with what was achieved, in words that whoever pays for it understands, not a list of commits. Say of each company its estimated time and, once, that it is an estimate. At the end, in one line, what was left halfway if it can be told. File nothing."#;

const FROM_AUDIO: &str = r#"This time there is only something to file: the transcript of a recording, made by a program. It does not say who speaks and some words are wrong, above all names. Take out what is worth keeping: agreements, tasks (with who has to do them, if it is said), ideas and requirements by project, dates. Leave out small talk and what was only being thought aloud. Put nothing that is not in the transcript. Names you are not sure of go in "doubts", 6 at most.
Also add "summary" to the block: Markdown in the language of the recording, 40 lines at most, with what was talked about, what was agreed, the tasks and who has them, and what was left to confirm."#;

const IN_VIEW: &str = r#"The user keeps an earlier answer of yours in view, the one in <in_view>, and goes through it. The app changes it right there: a line can read differently, be marked, go to another place or be taken out. So never write it again, neither whole nor the lines that change, unless they ask for a new one, and never say that it cannot be changed or that they have to ask for it again.
When the message touches any of its lines (they quote it, name it or it is clear from what they say), add "lines" to the block, before the rest, with those lines and no others:
<notes>{"lines":[{"n":"4","state":"changed","text":"the whole line as it reads now"},{"n":"12","state":"moved","to":"AC","at":"end"},{"n":"15","state":"removed"}],"changes":[...]}</notes>
"n" is the number the line has in the list ("4."), which is also how they call it. What has capital letters in brackets before it, as the titles do, goes by those letters: the user does not see them and you do not mention them. "state" is "changed" if it now says something else, with "text" written like the line was, without its number or its letters; "done" if it is done; "moved" if it only goes to another place; "removed" if they want it out of the list (delete it, take it off): it is no longer shown; "dropped" if it no longer goes and is left there, struck out; "answered" if they only asked about it or it stays the same. When they quote several, what they say is for all of them, unless it tells them apart. This is besides what there is to file, which goes in the block as always. With nothing to file, the block has only "lines".
To take a line to another place, whatever its state, add "to", with the letters of the title it goes under or the number of the line it goes next to, and "at": "end" (the last under that title, or right after that line) or "start" (the first, or right before). It keeps its number and takes with it what hangs from it. When what they say makes a line belong under another title of the list (it is for today now, or of another project), take it there without being asked, and put in its "text" what the title it leaves said, if it would be missed. If no title fits, change only its text. Taking a line out of the list, or out of view, touches only the list: its task stays in the notes. When what they delete is the task itself ("delete it", "it is not to be done"), it goes from both. A line marked (removed) is not shown; any other state brings it back.
While it is in view, only its lines have numbers. Any other list in your answer, even one they ask for, goes with letters instead ("- a) ...", "- b) ..."), so that a number they say is always one of these. The only exception is this same list, asked for again."#;

const IMAGES: &str = r#"The user pastes images: each [image: name] is one, a file of the folder {dir}. Look at the ones of the message at the end before answering, unless you have already been given them; at an earlier one, only if it matters. An image cannot be filed: what is worth keeping of it goes in words."#;

const ONLY: &str = r#"The user has chosen to work with {name} only. Whatever they write is about it, even if the messages before were about others: answer and file only what is of {name}. Some notes have things of several: leave out, without saying so, whatever is of the others{others}. {folder} If they ask about another one, say that {name} is what is chosen at the top of the window. What <machine> says, if it is above, is of the whole computer: answer with all of it, whoever it is of."#;

/// Everything that goes with a message.
struct Prompt<'a> {
    /// None if the user has not said where they keep them.
    notes: Option<&'a [Note]>,
    projects: &'a [Project],
    area: Option<Area<'a>>,
    /// Maps of the projects named and what the agents are doing.
    context: &'a str,
    machine: &'a str,
    /// The answer the user keeps in view, with its lines marked.
    in_view: &'a str,
    before: &'a str,
    /// What the user has been talking about, to choose the notes that go.
    about: &'a str,
    pending: &'a [ChatDoubt],
    /// How to do things, if it can (`permit::rules`).
    act: &'a str,
    /// Where the images are, if any is spoken of.
    images: Option<&'a Path>,
    /// What is planned (`agenda::told`).
    agenda: &'a str,
    /// It comes from the agenda.
    planned: bool,
    /// Now, "14:32".
    clock: &'a str,
    /// Day of what there is to file, if it is not today.
    day: Option<NaiveDate>,
    today: NaiveDate,
    what: &'a str,
    audio: bool,
}

/// What the user has chosen to work with.
#[derive(Clone, Copy)]
struct Area<'a> {
    name: &'a str,
    /// Its folder in the notes, if it has one.
    folder: Option<&'a str>,
    /// What belongs to the others.
    others: &'a str,
}

/// Leaves in `projects` those of an area and returns the names of the rest. `group`: the ones the
/// app has in it; without any, the ones called like its notes or, if none is, all of them.
fn split_projects(projects: &mut Vec<Project>, group: Vec<Project>, area: &ChatArea, own: &[String]) -> Vec<String> {
    let is_own = |p: &Project| {
        if area.projects.is_empty() {
            own.iter().any(|o| notebook::fold(o) == notebook::fold(&p.name))
        } else {
            group.iter().any(|g| g.dirs == p.dirs)
        }
    };
    if !projects.iter().any(is_own) {
        return Vec::new();
    }
    let rest = projects.iter().filter(|p| !is_own(p)).map(|p| p.name.clone()).collect();
    projects.retain(is_own);
    rest
}

/// Leaves only the notes of an area, whose folder is `top`. The ones outside every folder speak
/// of all: they stay without what they say is of the others. It is not left to the agent, which
/// sometimes tells the rest as well.
fn only_of(notes: &mut Vec<Note>, top: &str, own: &[String], rest: &[String]) {
    let tops: std::collections::BTreeSet<&str> = notes.iter().filter_map(|n| n.path.split_once('/').map(|p| p.0)).collect();
    let tops = tops.into_iter().filter(|t| *t != top && *t != log_folder() && !filing::is_meetings(t));
    let theirs: Vec<String> = tops.flat_map(|t| notebook::own_names(notes, t)).chain(rest.iter().cloned()).collect();
    notes.retain(|n| n.path.split_once('/').is_none_or(|(t, _)| t == top));
    for n in notes.iter_mut().filter(|n| !n.path.contains('/')) {
        n.text = notebook::without(&n.text, &theirs, own);
    }
}

/// What belongs to the areas that are not chosen, by its name: the notes that speak of all of
/// them do not say what is of each one.
fn others(notes: &[Note], own: Option<&str>, projects: &[String]) -> String {
    let mut list: Vec<(&str, Vec<&str>)> = Vec::new();
    for n in notes {
        let Some((top, _)) = n.path.split_once('/').filter(|(t, _)| Some(*t) != own && *t != log_folder() && !filing::is_meetings(t)) else { continue };
        match list.iter_mut().find(|l| l.0 == top) {
            Some(l) if l.1.len() < 15 => l.1.push(n.stem()),
            Some(_) => {}
            None => list.push((top, vec![n.stem()])),
        }
    }
    let mut all: Vec<String> = list.into_iter().map(|(top, names)| format!("{top} ({})", names.join(", "))).collect();
    if !projects.is_empty() {
        all.push(format!("the projects {}", projects.join(", ")));
    }
    if all.is_empty() {
        String::new()
    } else {
        format!(": {}", cut(&all.join("; "), 4000))
    }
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
        if !self.audio {
            s += &format!("<agenda>\n{}</agenda>\n", if self.agenda.is_empty() { "(Nothing is planned.)\n" } else { self.agenda });
        }
        if !self.in_view.is_empty() {
            s += &format!("<in_view>\n{}</in_view>\n", self.in_view);
        }
        if !self.before.is_empty() {
            s += &format!("<conversation note=\"what was filed is already in the notes\">\n{}</conversation>\n", self.before);
        }
        if !self.pending.is_empty() {
            let list: String = self.pending.iter().enumerate().map(|(i, d)| format!("{}. {} — {}\n", i + 1, d.note, d.question)).collect();
            s += &format!("<pending_questions>\n{list}</pending_questions>\n");
        }
        s += &format!(
            "\n{}\n",
            RULES
                .replace("{asked}", if self.act.is_empty() { ASKED_READ } else { ASKED_ACT })
                .replace("{rules}", rules_note())
                .replace("{date_format}", if es() { "DD-MM-YYYY" } else { "YYYY-MM-DD" })
        );
        // What is planned plans nothing, and a recording is of another time.
        if !self.planned && !self.audio {
            s += &format!("\n{AGENDA}\n");
        }
        if !self.act.is_empty() {
            s += &format!("\n{}\n", self.act);
        }
        if self.audio {
            s += &format!("\n{FROM_AUDIO}\n");
        }
        if !self.in_view.is_empty() {
            s += &format!("\n{IN_VIEW}\n");
        }
        if let Some(dir) = self.images {
            s += &format!("\n{}\n", IMAGES.replace("{dir}", &dir.display().to_string()));
        }
        if let Some(Area { name, folder, others }) = self.area {
            let folder = match folder {
                Some(f) => format!("Its notes are in the folder \"{f}\", and so is any new one."),
                None => format!("It has no folder in the notes yet: a new one goes in \"{name}/\"."),
            };
            s += &format!("\n{}\n", ONLY.replace("{name}", name).replace("{folder}", &folder).replace("{others}", others));
        }
        if self.notes.is_none() {
            s += "\nThe user has not said yet where they keep their notes. If there is something to file, the block is just <notes>{}</notes>: the app tells them how to choose it.\n";
        }
        let named = |d: NaiveDate| format!("{} {}", weekday(d), shown(d));
        let from = self.day.unwrap_or(self.today);
        let after: Vec<String> = (1..8).map(|n| named(from + Duration::days(n))).collect();
        if self.planned {
            s += &format!("\n{PLANNED}\n");
        }
        s += &format!("\nToday is {} and it is {}.", named(self.today), self.clock);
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

fn day_at(ms: i64) -> Option<NaiveDate> {
    chrono::DateTime::from_timestamp_millis(ms).map(|t| t.with_timezone(&chrono::Local).date_naive())
}

fn updated() -> &'static str {
    tr("Updated in the answer above.", "Actualizado en la respuesta de arriba.")
}

fn cut(s: &str, max: usize) -> String {
    let mut out: String = s.trim().chars().take(max).collect();
    if out.len() < s.trim().len() {
        out.push('…');
    }
    out
}

/// What the user writes about some lines of an answer (`quote`), with them.
fn about_lines(quote: &str, text: &str) -> String {
    let about = tr("About", "Sobre");
    match quote.lines().count() {
        0 => text.into(),
        1 => format!("{about} «{quote}»:\n{text}"),
        _ => format!("{about}:\n{}\n\n{text}", quote.lines().map(|l| format!("- «{l}»")).collect::<Vec<_>>().join("\n")),
    }
}

const IMAGE_MARK: &str = "[image: ";

/// What the user writes with the images that go with it, named as the agent is told (`IMAGES`).
fn with_images(text: &str, images: &[String]) -> String {
    images.iter().fold(text.to_string(), |s, i| format!("{s}\n{IMAGE_MARK}{i}]")).trim_start().into()
}

/// An image the page sends as a `data:` URL, with the name of its file. What it is, its bytes say.
fn read_image(data: &str) -> Result<(String, Vec<u8>)> {
    let bytes = data.split_once(";base64,").and_then(|(_, b)| base64::engine::general_purpose::STANDARD.decode(b).ok()).unwrap_or_default();
    let kind = match bytes.as_slice() {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0xff, 0xd8, 0xff, ..] => "jpg",
        [b'G', b'I', b'F', b'8', ..] => "gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "webp",
        _ => crate::bail!("{}", tr("That image cannot be read", "Esa imagen no se puede leer")),
    };
    if bytes.len() > IMAGE_MAX {
        crate::bail!("{}", tr("The image is too large", "La imagen es demasiado grande"));
    }
    let id = sha1_smol::Sha1::from(&bytes).digest().to_string();
    Ok((format!("{}.{kind}", &id[..16]), bytes))
}

impl ChatMessage {
    /// What the user wrote, with what it is about and its images.
    fn said(&self) -> String {
        with_images(&about_lines(&self.quote, &self.text), &self.images)
    }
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
            quote: String::new(),
            images: Vec::new(),
            marks: Vec::new(),
            now: None,
            agenda: Vec::new(),
            planned: None,
        });
        while self.messages.len() > MAX_MESSAGES {
            // The one in view stays.
            self.messages.remove(usize::from(self.messages[0].id == self.pinned));
        }
        self.messages.last_mut().expect("just added")
    }

    /// The answer in view.
    fn in_view(&self) -> Option<&ChatMessage> {
        self.messages.iter().find(|m| m.id == self.pinned)
    }

    /// The user goes on after an answer with things to go through: it stays in view, unless they
    /// took it away or are already with another one. They are if they put it there or if, today,
    /// they have replied to some of it; otherwise they may have asked for a better list.
    fn keep_in_view(&mut self) {
        let begun = |m: &ChatMessage| !m.marks.is_empty() || self.queue.iter().any(|j| j.lines.iter().any(|l| l.message == m.id));
        if self.in_view().is_some_and(|m| self.by_hand || (begun(m) && day_at(m.at) == day_at(now_ms()))) {
            return;
        }
        let last = self.messages.iter().rev().find(|m| m.role == ChatRole::Agent && !m.text.is_empty());
        if let Some(m) = last.filter(|m| m.id != self.unpinned && pinned::is_list(&m.text)) {
            (self.pinned, self.by_hand) = (m.id, false);
        }
    }

    /// Writes down what became of the lines of answer `id`. The ones the user replied to are
    /// seen to, even if the agent says nothing of them.
    fn mark(&mut self, id: i64, mut marks: Vec<LineMark>, replied: &[ChatLine], by: i64) {
        for r in replied {
            let there = r.message == id && marks.iter().any(|m| m.line == r.line);
            if r.message == id && !there {
                marks.push(LineMark { line: r.line, state: LineState::Answered, text: String::new(), by, to: None, first: false });
            }
        }
        if let Some(m) = self.messages.iter_mut().find(|m| m.id == id) {
            m.marks.append(&mut marks);
        }
    }

    /// What message `id` did can be undone: what it wrote in the notes, the lines it changed and
    /// what it planned.
    fn can_undo(&mut self, id: i64, day: NaiveDate, files: Vec<Touched>, agenda: Vec<agenda::Before>) {
        self.undo.push(Undo { id, day: day.to_string(), files, agenda });
        self.messages.iter_mut().filter(|m| m.id == id).for_each(|m| m.can_undo = true);
        while self.undo.len() > MAX_UNDO {
            let old = self.undo.remove(0).id;
            self.messages.iter_mut().filter(|m| m.id == old).for_each(|m| m.can_undo = false);
        }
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
    /// `in_view`: the answer that goes on its own.
    fn before(&self, now: i64, in_view: i64) -> String {
        let mut out: Vec<String> = Vec::new();
        let mut size = 0;
        for m in self.messages.iter().rev().filter(|m| m.role != ChatRole::User || m.id < now) {
            let text = match m.role {
                ChatRole::User => format!("User: {}\n", cut(&m.said(), 1500)),
                ChatRole::Agent if m.undone => "You filed or changed something that the user has undone.\n".into(),
                ChatRole::Agent => {
                    let said = match m.text.as_str() {
                        "" => String::new(),
                        _ if m.id == in_view => "You: (what is in <in_view>)\n".into(),
                        text => format!("You: {}\n", cut(text, 2500)),
                    };
                    let said = m.changes.iter().fold(said, |s, c| s + &format!("Filed in {}: {}\n", c.file, cut(&c.text, 300)));
                    m.agenda.iter().fold(said, |s, c| s + &format!("In the agenda, {:?}: {} at {}\n", c.did, cut(&c.item.text, 300), c.item.at))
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
        last.map(|m| if m.role == ChatRole::User { cut(&m.said(), 1500) } else { m.changes.iter().map(|c| format!("{} {}\n", c.file, cut(&c.text, 300))).collect() })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// What the user wrote before `now`, to know what "it" is.
    fn last_said(&self, now: i64) -> String {
        self.messages.iter().rev().find(|m| m.role == ChatRole::User && m.id < now).map(ChatMessage::said).unwrap_or_default()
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

impl Saved {
    /// What a notice says of the answer to `message`, with the chat out of the screen.
    fn told(&self, message: i64, by: &str) -> Option<(String, String)> {
        let asked = self.messages.iter().find(|m| m.id == message)?;
        let m = self.messages.last().filter(|m| m.id > message && m.role != ChatRole::User)?;
        let short = |s: &str| {
            let t = plain_line(s);
            if t.chars().count() > 180 {
                format!("{}…", t.chars().take(180).collect::<String>())
            } else {
                t
            }
        };
        let title = match (asked.planned, m.role) {
            (Some(AgendaKind::Do), ChatRole::Agent) => format!("⏰ {}", short(&asked.text)),
            (Some(_), ChatRole::Agent) => asked.text.clone(),
            (_, ChatRole::Error) => format!("{}: {}", tr("It could not be done", "No se pudo hacer"), short(&asked.text)),
            _ if m.changes.is_empty() && m.agenda.iter().any(|a| a.did != AgendaDid::Removed) => tr("In the agenda", "En la agenda").into(),
            _ if !m.changes.is_empty() => tr("Noted", "Anotado").into(),
            _ if es() => format!("{by} respondió"),
            _ => format!("{by} has answered"),
        };
        let now = agenda::now();
        let planned = m.agenda.iter().filter_map(|a| Some((a, agenda::parse_at(&a.item.at)?))).map(|(a, t)| {
            let when = if a.did == AgendaDid::Removed { tr("removed", "quitado").to_string() } else { agenda::when(t, now) };
            format!("{} ({when})", plain_line(&a.item.text))
        });
        let filed = m.changes.iter().map(|c| format!("{} → {}", plain_line(&c.text), c.file.rsplit('/').next().unwrap_or("").trim_end_matches(".md")));
        let doubts = (m.doubts > 0).then(|| if es() { format!("Preguntas para el final: {}", m.doubts) } else { format!("Questions for the end: {}", m.doubts) });
        let first = if m.changes.is_empty() && m.agenda.is_empty() { first_line(&m.text) } else { String::new() };
        let body: Vec<String> = std::iter::once(first).filter(|f| !f.is_empty()).chain(planned).chain(filed).chain(doubts).take(4).map(|l| short(&l)).collect();
        Some((title, body.join("\n")))
    }
}

/// A line of Markdown as it is read, without its marks.
fn plain_line(s: &str) -> String {
    static LINK: OnceLock<regex_lite::Regex> = OnceLock::new();
    let link = LINK.get_or_init(|| regex_lite::Regex::new(r"\[([^\]]+)\]\([^)]*\)").expect("valid regex"));
    let s = link.replace_all(s.trim(), "$1").replace("[[", "").replace("]]", "");
    let s = s.trim_start_matches(['#', '>', ' ']);
    let s = ["- [ ] ", "- [x] ", "- ", "* "].iter().find_map(|m| s.strip_prefix(m)).unwrap_or(s);
    s.replace("**", "").replace('`', "").split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn first_line(s: &str) -> String {
    // A title says what it is about, not what it says.
    let line = |title: bool| s.lines().filter(|l| title || !l.trim_start().starts_with('#')).map(plain_line).find(|l| !l.is_empty());
    line(false).or_else(|| line(true)).unwrap_or_default()
}

/// Of what the user did not write, in which language to answer.
fn in_language() -> &'static str {
    tr("Write it in English.", "Write it in Spanish.")
}

fn monday(d: NaiveDate) -> NaiveDate {
    d - Duration::days(i64::from(d.weekday().num_days_from_monday()))
}

impl Chat {
    pub fn load(data_dir: &Path) -> Self {
        let file = data_dir.join("chat.json");
        let mut saved: Saved = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        // The app closed with work to do: it is not repeated on its own.
        for job in std::mem::take(&mut saved.queue) {
            saved.fail(tr("Vértice closed before answering this.", "Vértice se cerró antes de responder esto.").into(), job);
        }
        let chat = Chat {
            file,
            dir: data_dir.join("general-chat"),
            images: data_dir.join("chat-images"),
            saved: Mutex::new(saved),
            now: Default::default(),
            told: Default::default(),
            views: Default::default(),
        };
        chat.sweep(&lock(&chat.saved));
        chat
    }

    /// Deletes the images that no message has any more.
    fn sweep(&self, s: &Saved) {
        let kept: std::collections::HashSet<&String> = s.messages.iter().flat_map(|m| &m.images).chain(s.failed.iter().flat_map(|f| &f.1.images)).collect();
        for f in std::fs::read_dir(&self.images).into_iter().flatten().flatten() {
            if !kept.contains(&f.file_name().to_string_lossy().into_owned()) {
                let _ = std::fs::remove_file(f.path());
            }
        }
    }

    /// An image of a message as a `data:` URL, to show it.
    pub fn image(&self, name: &str) -> Result<String> {
        // Only a file of that folder.
        let own = Path::new(name).file_name().ok_or(tr("That image cannot be read", "Esa imagen no se puede leer"))?;
        crate::agents::Watcher::image_data(&self.images.join(own))
    }

    fn store(&self, s: &Saved) {
        let done = serde_json::to_vec(s).map_err(|e| e.to_string()).and_then(|b| write_atomic(&self.file, &b).map_err(|e| e.to_string()));
        if let Err(e) = done {
            crate::util::log(format!("Could not save the chat: {e}"));
        }
    }

    pub fn view(&self, app: &AppHandle) -> ChatView {
        let speech = app.state::<Speech>().view();
        let agenda = app.state::<Agenda>();
        let s = lock(&self.saved);
        let n = lock(&self.now);
        let place = |p: &Path| NotesPlace { path: p.display().to_string(), name: folder_name(p), obsidian: notebook::is_obsidian(p) };
        let root = PathBuf::from(&s.place);
        ChatView {
            n: self.views.fetch_add(1, Ordering::Relaxed),
            place: (!s.place.is_empty() && root.is_dir()).then(|| place(&root)),
            found: notebook::obsidian_vaults().iter().map(|p| place(p)).collect(),
            areas: if s.place.is_empty() { Vec::new() } else { notebook::main_folders(&root).into_iter().filter(|f| f != log_folder() && !filing::is_meetings(f)).collect() },
            messages: s.messages.iter().map(|m| ChatMessage { now: pinned::arranged(&m.text, &m.marks), ..m.clone() }).collect(),
            pin: s.in_view().map(|m| ChatPin { id: m.id, waiting: s.queue.iter().flat_map(|j| &j.lines).filter(|l| l.message == m.id).map(|l| l.line).collect() }),
            doubts: s.doubts.clone(),
            ending: s.ending,
            busy: n.busy,
            partial: n.partial.clone(),
            step: n.step.clone(),
            permit: n.permit.clone(),
            queued: (s.queue.len() as u32).saturating_sub(u32::from(n.busy)),
            waiting: s.waiting.len() as u32,
            open: s.messages.iter().any(|m| m.id > s.ended && !m.undone && !m.changes.is_empty()),
            speech,
            agenda: agenda.items(),
            due: agenda.due(),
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

    /// Keeps the notes in `path` from now on, with the rules to start with if it has none.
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
                filing::start_rules(Path::new(&path))?;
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

    /// Every note, the latest changed first.
    pub fn note_list(&self) -> Result<Vec<NoteItem>> {
        let mut notes = notebook::read(&self.root()?);
        notes.sort_by_key(|n| std::cmp::Reverse(n.at));
        let log = |p: &str| p.split('/').next() == Some(filing::log_folder());
        Ok(notes.into_iter().map(|n| NoteItem { log: log(&n.path), path: n.path, at: n.at }).collect())
    }

    /// A note by its path or, as the links between them do, by its name alone.
    pub fn note_read(&self, name: &str) -> Result<NoteText> {
        read_note(&self.root()?, name)
    }

    /// Writes a note the user changed in the chat window. `was`: how it was when they opened it.
    pub fn note_save(&self, path: &str, text: &str, was: &str) -> Result<NoteText> {
        save_note(&self.root()?, path, text, was)
    }

    // ---------- what the user does ----------

    /// Sends a message, which may reply to some lines of an earlier answer: then that answer is
    /// the one that stays in view. `images`: the ones pasted in it, as `data:` URLs.
    pub fn send(&self, app: &AppHandle, by: ChatBy, text: &str, lines: Vec<ChatLine>, images: Vec<String>) -> Result<()> {
        let text = text.trim();
        if images.len() > MAX_IMAGES {
            crate::bail!("{}", tr("There are too many images for one message", "Son demasiadas imágenes para un mensaje"));
        }
        let images = images.iter().map(|i| read_image(i)).collect::<Result<Vec<_>>>()?;
        if (text.is_empty() && images.is_empty()) || text.len() > MAX_TEXT {
            crate::bail!("{}", if text.is_empty() { tr("Write something", "Escribe algo") } else { tr("The message is too long", "El mensaje es demasiado largo") });
        }
        let quote = {
            let s = lock(&self.saved);
            let one = |l: &ChatLine| {
                let m = s.messages.iter().find(|m| m.id == l.message && m.role == ChatRole::Agent)?;
                // One each, to tell them apart.
                pinned::quote(&m.text, &m.marks, l.line)
            };
            let quotes: Option<Vec<String>> = lines.iter().map(one).collect();
            quotes.ok_or(tr("That line is no longer in the conversation", "Esa línea ya no está en la conversación"))?.join("\n")
        };
        self.add(app, by, Work::Message(about_lines(&quote, text)), Said { text: text.into(), lines, quote, images })
    }

    /// Keeps an answer in view, or none.
    pub fn pin(&self, id: Option<i64>) -> Result<()> {
        self.edit(|s| {
            match id {
                Some(id) if s.messages.iter().any(|m| m.id == id && m.role == ChatRole::Agent) => (s.pinned, s.by_hand) = (id, true),
                Some(_) => {}
                None => (s.unpinned, s.by_hand) = (std::mem::take(&mut s.pinned), false),
            }
            Ok(())
        })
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
            self.add(app, by.clone(), Work::Audio(f), Said { text: format!("🎙 {name}"), ..Default::default() })?;
        }
        Ok(())
    }

    /// What the user has said to the microphone, as text for them to look over: nothing is sent
    /// nor kept. `audio`: a recording in base64.
    pub fn dictate(&self, app: &AppHandle, audio: &str) -> Result<String> {
        let bytes = base64::engine::general_purpose::STANDARD.decode(audio).map_err(|e| e.to_string())?;
        if bytes.is_empty() || bytes.len() > DICTATED_MAX {
            crate::bail!("{}", tr("There is nothing to listen to", "No hay nada que escuchar"));
        }
        let speech = app.state::<Speech>();
        let file = std::env::temp_dir().join(format!("vertice-voice-{}.webm", now_ms()));
        std::fs::write(&file, bytes)?;
        let said = speech.dictated(&file, &self.names());
        let _ = std::fs::remove_file(&file);
        let text = said?.pieces.iter().map(|p| p.text.trim()).collect::<Vec<_>>().join(" ");
        if text.trim().is_empty() {
            crate::bail!("{}", tr("No words were heard", "No se oyeron palabras"));
        }
        Ok(text.trim().to_string())
    }

    /// The user begins to dictate, or leaves it without saying anything.
    pub fn dictating(&self, app: &AppHandle, on: bool) -> Result<()> {
        let speech = app.state::<Speech>();
        if on {
            speech.prepare(&self.names())
        } else {
            speech.forget();
            Ok(())
        }
    }

    /// The names in the notes, for them to be written as they are.
    fn names(&self) -> String {
        self.root().map(|r| notebook::names(&notebook::read(&r), 220)).unwrap_or_default()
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
            self.add(app, by.clone(), Work::Answers(list), Said { text, ..Default::default() })?;
        }
        Ok(())
    }

    /// Asks what was in the agenda, whose time has come. `by`: who answers; it only reads.
    pub fn planned(&self, app: &AppHandle, by: ChatBy, item: &AgendaItem) -> Result<()> {
        let text = match item.kind {
            AgendaKind::Morning => tr("Summary of the morning", "Resumen de la mañana"),
            AgendaKind::Report => tr("What I did this week", "Qué hice esta semana"),
            AgendaKind::Do | AgendaKind::Remind => &item.text,
        };
        let by = ChatBy { area: item.area.clone(), mode: ChatMode::Read, ..by };
        self.add(app, by, Work::Planned(item.kind, item.text.clone()), Said { text: text.into(), ..Default::default() })
    }

    fn add(&self, app: &AppHandle, by: ChatBy, work: Work, said: Said) -> Result<()> {
        if !by.model.is_empty() && !cli::valid_model(&by.model) {
            crate::bail!("{}", tr("Unknown model", "Modelo desconocido"));
        }
        let planned = if let Work::Planned(kind, _) = work { Some(kind) } else { None };
        if planned.is_none() {
            app.state::<Agenda>().set_by(&by);
        }
        self.edit(|s| {
            let Said { text, lines, quote, images } = said;
            for (name, bytes) in &images {
                write_atomic(&self.images.join(name), bytes)?;
            }
            let images: Vec<String> = images.into_iter().map(|i| i.0).collect();
            match lines.first() {
                Some(l) if l.message == s.pinned => {}
                Some(l) => (s.pinned, s.by_hand) = (l.message, false),
                None if matches!(work, Work::Message(_)) => s.keep_in_view(),
                None => {}
            }
            let m = s.push(ChatRole::User, text);
            (m.quote, m.images, m.planned) = (quote, images.clone(), planned);
            let message = m.id;
            let asked = s.ending;
            // Something else to see to; the answers to the questions are part of finishing.
            s.ending &= matches!(work, Work::Answers(_) | Work::Planned(..));
            s.queue.push_back(Job { by, work, message, asked, lines, images });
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
            n.permit = None;
            self.told.notify_all();
            if n.pid != 0 {
                kill_tree(n.pid);
            }
        }
    }

    /// What the user says to what the agent asks for. `id`: what they were shown; if it is no
    /// longer that, nothing is answered.
    pub fn permit(&self, id: i64, answer: PermitAnswer) {
        let mut n = lock(&self.now);
        if n.permit.as_ref().is_some_and(|p| p.id == id) {
            n.permit = None;
            n.permitted = Some(answer);
            self.told.notify_all();
        }
    }

    /// Shows what the agent asks for (`tell`) and waits for the user, however long they take.
    fn allowed(&self, p: &ChatPermit, tell: impl Fn()) -> bool {
        let mut n = lock(&self.now);
        if !n.all && !n.stopped {
            n.permit = Some(ChatPermit { id: self.views.fetch_add(1, Ordering::Relaxed), ..p.clone() });
            n.permitted = None;
            drop(n);
            tell();
            n = lock(&self.now);
            while n.permitted.is_none() && !n.stopped {
                n = self.told.wait(n).unwrap_or_else(|e| e.into_inner());
            }
            n.all = n.permitted == Some(PermitAnswer::All);
        }
        !n.stopped && (n.all || n.permitted == Some(PermitAnswer::Yes))
    }

    /// Leaves the notes and the agenda as they were before the changes of a message.
    pub fn undo(&self, agenda: &Agenda, id: i64) -> Result<()> {
        let root = self.root();
        self.edit(|s| {
            let Some(i) = s.undo.iter().position(|u| u.id == id) else { crate::bail!("{}", tr("It can no longer be undone", "Ya no se puede deshacer")) };
            // It may have changed only lines of the answer in view.
            let root = if s.undo[i].files.is_empty() { None } else { Some(root.map_err(|e| e.0)?) };
            if let Some(root) = &root {
                filing::put_back(root, &s.undo[i].files)?;
            }
            let undone = s.undo.remove(i);
            agenda.put_back(&undone.agenda);
            // The lines of the answer in view read again as they did.
            s.messages.iter_mut().for_each(|m| m.marks.retain(|k| k.by != id));
            if let Some(m) = s.messages.iter_mut().find(|m| m.id == id) {
                (m.can_undo, m.undone) = (false, true);
                let at = chrono::DateTime::from_timestamp_millis(m.at).map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default();
                if let (Some(day), Some(root), false) = (parse_day(&undone.day), &root, undone.files.is_empty()) {
                    let _ = filing::add_to_log(root, day, &format!("_{} {at}._\n", tr("Undone: what was filed at", "Deshecho: lo que se acomodó a las")));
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
            self.sweep(s);
            (s.pinned, s.by_hand) = (0, false);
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
                                job.lines.extend(&next.lines);
                                job.images.extend(next.images.iter().cloned());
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
            let by = job.by.agent.name();
            let (planned, message) = (matches!(job.work, Work::Planned(..)), job.message);
            let tell = !stopped && (planned || !crate::ui::chat_in_view(app));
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
                if tell {
                    if let Some((title, body)) = s.told(message, by) {
                        crate::notify::show(app, &title, &body, crate::ui::CHAT);
                    }
                }
                Ok(())
            });
        }
        self.push(app);
    }

    fn run(&self, app: &AppHandle, job: &Job) -> Result<()> {
        match &job.work {
            Work::Message(text) => {
                let said = if text.is_empty() { tr("(image)", "(imagen)") } else { text };
                self.reply(app, job, &with_images(text, &job.images), said, None, None)
            }
            Work::Answers(list) => {
                let what = list.iter().map(|(d, a)| format!("Note: {}\nYou asked: {}\nThe user answers: {a}", d.note, d.question)).collect::<Vec<_>>().join("\n\n");
                let said = list.iter().map(|(d, a)| format!("{} → {a}", d.note)).collect::<Vec<_>>().join("\n");
                self.reply(app, job, &what, &said, list.first().and_then(|l| parse_day(&l.0.day)), None)
            }
            Work::Audio(audio) => self.listen(app, job, audio),
            Work::Planned(kind, text) => {
                let what = match kind {
                    AgendaKind::Morning => format!("{MORNING}\n\n{}", in_language()),
                    AgendaKind::Report => format!("{REPORT}\n\n{}", in_language()),
                    AgendaKind::Do | AgendaKind::Remind => text.clone(),
                };
                self.reply(app, job, &what, text, None, None)
            }
        }
    }

    /// Where the tool runs: an empty folder, with the account chosen for the chat.
    fn place(&self, app: &AppHandle, by: &ChatBy, projects: &[Project], mode: ChatMode) -> Result<Place> {
        let dir = if by.agent == ChatAgent::Gemini { permit::hold(&self.dir, mode)? } else { self.dir.clone() };
        std::fs::create_dir_all(&dir)?;
        // Antigravity has one login per Windows user.
        let id = if by.agent == ChatAgent::Gemini { "" } else { &by.account };
        let (_, vars) = lock(&app.state::<Arc<Core>>().folders).account_env(id)?;
        let mut extra: Vec<PathBuf> = projects.iter().flat_map(|p| &p.dirs).cloned().collect();
        extra.sort();
        extra.dedup();
        Ok(Place { dir, extra, vars })
    }

    /// What goes with a message about the projects it names, the agents and the computer. `all`: the
    /// projects of every company, which is whose the ports and the containers may be.
    fn context(&self, app: &AppHandle, projects: &[Project], all: &[Project], text: &str, last: &str, planned: Option<AgendaKind>) -> String {
        let groups = app.state::<Agenda>().groups();
        let logs = |from, to| self.root().map(|r| filing::logs(&r, from, to)).unwrap_or_default();
        let did = |(from, to)| activity::told(projects, &groups, &self.dir, from, to, &logs(from, to));
        match planned {
            Some(AgendaKind::Morning) => return repos::told(&repos::states(projects), &groups),
            Some(AgendaKind::Report) => return did((monday(today()), today())),
            _ => {}
        }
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
        if repos::asked(text) || (asks && named.is_empty() && repos::asked(last)) {
            s += &repos::told(&repos::states(projects), &groups);
        }
        if let Some(days) = activity::asked(text, today()) {
            s += &did(days);
        }
        // "And the 5173?" goes on with the message before.
        if let Some(ask) = machine::asked(text, today()).or_else(|| machine::goes_on(text, last, today()).filter(|_| asks && named.is_empty())) {
            self.step(app, StepKind::Search, tr("in this computer", "en este equipo").into());
            s += &machine::told(&ask, &machine::Known { projects: all, groups: &groups, own: &self.dir, system: SYSTEM }, &|| !self.stopped());
        }
        s
    }

    /// Asks the agent, shows its answer and files what it says.
    fn reply(&self, app: &AppHandle, job: &Job, what: &str, said: &str, day: Option<NaiveDate>, audio: Option<(&str, &str)>) -> Result<()> {
        let root = self.root();
        let planned = if let Work::Planned(kind, _) = job.work { Some(kind) } else { None };
        // Only a message may have nothing to file.
        let message = planned.is_some() || matches!(job.work, Work::Message(_));
        if !message {
            root.as_ref().map_err(|e| e.0.clone())?;
        }
        if !message {
            self.step(app, StepKind::Filing, String::new());
        }
        let begun = Instant::now();
        let mut notes = root.as_ref().ok().map(|r| notebook::read(r));
        let area = job.by.area.as_ref();
        let mut projects = lock(&app.state::<Arc<Core>>().folders).projects(&[]);
        let of_everyone = projects.clone();
        let mut others = String::new();
        let folder = area.and_then(|a| folder_of(root.as_ref().ok()?, &a.name));
        if let Some(a) = area {
            let all = notes.as_deref().unwrap_or_default();
            let top = folder.as_deref().unwrap_or(&a.name);
            let mut own = notebook::own_names(all, top);
            let rest = split_projects(&mut projects, lock(&app.state::<Arc<Core>>().folders).projects(&a.projects), a, &own);
            own.extend(projects.iter().filter(|_| !rest.is_empty()).map(|p| p.name.clone()));
            others = self::others(all, folder.as_deref(), &rest);
            if let Some(notes) = notes.as_mut() {
                only_of(notes, top, &own, &rest);
            }
        }
        let (before, about, last, pending, in_view) = {
            let s = lock(&self.saved);
            // A recording has nothing to do with it.
            let in_view = s.in_view().filter(|_| audio.is_none()).map(|m| (m.id, pinned::numbered(&m.text, &m.marks)));
            let id = in_view.as_ref().map_or(0, |v| v.0);
            match planned {
                // It has nothing to do with what is being talked about.
                Some(_) => (String::new(), PLANNED_ABOUT.to_string(), String::new(), Vec::new(), None),
                None => (s.before(job.message, id), s.about(job.message), s.last_said(job.message), s.doubts.clone(), in_view),
            }
        };
        let agenda = app.state::<Agenda>();
        let items = agenda.items();
        let context = if message { self.context(app, &projects, &of_everyone, what, &last, planned) } else { String::new() };
        // Only what the user writes can ask for something to be done: not a recording, nor what is
        // asked with nobody to answer for it.
        let mode = if message && planned.is_none() { job.by.mode } else { ChatMode::Read };
        let act = permit::rules(job.by.agent, mode);
        let images = (what.contains(IMAGE_MARK) || before.contains(IMAGE_MARK)).then_some(self.images.as_path());
        let machine = app.state::<Speech>().describe();
        let input = Prompt {
            notes: notes.as_deref(),
            projects: &projects,
            area: area.map(|a| Area { name: &a.name, folder: folder.as_deref(), others: &others }),
            context: &context,
            machine: &machine,
            in_view: in_view.as_ref().map_or("", |v| &v.1),
            before: &before,
            about: &about,
            pending: &pending,
            act: &act,
            images,
            agenda: &agenda::told(&items, &agenda.due()),
            planned: planned.is_some(),
            clock: &agenda::clock(agenda::now()),
            day,
            today: today(),
            what,
            audio: audio.is_some(),
        }
        .text();
        let mut place = self.place(app, &job.by, &projects, mode)?;
        place.extra.extend(images.map(Path::to_path_buf));
        let pasted: Vec<PathBuf> = job.images.iter().map(|i| self.images.join(i)).collect();
        let system = if mode.acts() { SYSTEM_ACT } else { SYSTEM };
        let ask = cli::Ask { agent: job.by.agent, place: &place, model: &job.by.model, system, input: &input, images: &pasted, tools: audio.is_none(), mode };
        let ready = begun.elapsed();
        let mut answer = (String::new(), None);
        for _ in 0..2 {
            let begun = Instant::now();
            let text = cli::ask(&ask, &mut |l| self.follow(app, job.by.agent, l))?;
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
            // What it has done is not done twice.
            if message && answer.1.is_none() || matches!(answer.1, Some(Ok(_))) || mode.acts() {
                break;
            }
            crate::util::log(format!("Chat: {} did not say what to file", job.by.agent.name()));
        }
        let (mut reply, plan) = answer;
        let in_view = in_view.map_or(0, |v| v.0);
        // An answer with nothing to file. It may still say what becomes of the lines in view, or
        // have planned something.
        let only_said = |reply: String, lines: &[serde_json::Value], (did, before): (Vec<AgendaChange>, Vec<agenda::Before>)| {
            self.edit(|s| {
                let m = s.push(ChatRole::Agent, reply);
                m.agenda = did;
                let by = m.id;
                let marks = s.messages.iter().find(|m| m.id == in_view).map(|m| pinned::read(lines, &m.text, &m.marks, by)).unwrap_or_default();
                let changes = pinned::changes(&marks);
                s.mark(in_view, marks, &job.lines, by);
                if changes || !before.is_empty() {
                    s.can_undo(by, today(), Vec::new(), before);
                }
                Ok(())
            })
        };
        let Some(plan) = plan else {
            if message {
                return only_said(reply, &[], Default::default());
            }
            crate::bail!("{}", tr("The agent did not say what to file. Try again.", "El agente no dijo qué acomodar. Vuelve a intentarlo."));
        };
        let mut plan = match plan {
            Ok(p) => p,
            Err(e) => {
                // What it has done is said, even if what to file is not understood.
                if mode.acts() && !reply.is_empty() {
                    only_said(reply, &[], Default::default())?;
                }
                return Err(e);
            }
        };
        if planned.is_some() {
            // There is nobody to ask, and a summary is only read.
            plan.doubts.clear();
            plan.agenda.clear();
            plan.end = false;
            if planned != Some(AgendaKind::Do) {
                (plan.changes, plan.known) = Default::default();
            }
        }
        // First of all: it does not need the notes. A recording plans nothing.
        let (ops, wrong) = agenda::read(if audio.is_some() { &[] } else { &plan.agenda }, &items, area, agenda::now());
        for w in wrong {
            reply = format!("{reply}\n\n⚠ {w}").trim_start().to_string();
        }
        let agenda = agenda.apply(ops);
        let Ok(root) = root else {
            let nothing = plan.changes.is_empty() && plan.known.is_empty() && plan.doubts.is_empty();
            if nothing && !(plan.lines.is_empty() && plan.agenda.is_empty() && planned.is_none()) {
                let said = if reply.is_empty() && agenda.0.is_empty() { updated().into() } else { reply };
                return only_said(said, &plan.lines, agenda);
            }
            // What was asked is answered; what was to be kept waits for somewhere to keep it.
            if !reply.is_empty() || !agenda.0.is_empty() {
                only_said(reply, &[], agenda)?;
            }
            return Err(root.err().unwrap_or_else(|| "".into()));
        };

        let day = parse_day(&plan.date).filter(|_| message).or(day).unwrap_or_else(today);
        // The notes may have changed while it was thinking.
        let notes = notebook::read(&root);
        let mut done = filing::apply(&root, &notes, &plan.changes, day, &projects);
        plan.doubts.append(&mut done.doubts);
        // Nothing of what it says could be written: the lines in view do not say otherwise.
        if done.changes.is_empty() && !plan.changes.is_empty() {
            plan.lines.clear();
        }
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
            let (did, before) = agenda;
            if !filed && reply.is_empty() && did.is_empty() && s.ending {
                return Ok(()); // what it says next is the end
            }
            let marks = s.in_view().filter(|m| m.id == in_view).map(|m| pinned::read(&plan.lines, &m.text, &m.marks, 0)).unwrap_or_default();
            let text = match reply.as_str() {
                "" if filed || !did.is_empty() => reply,
                "" if !marks.is_empty() => updated().into(),
                "" => tr("There was nothing to file.", "No había nada que acomodar.").into(),
                _ => reply,
            };
            let by = s.push(ChatRole::Agent, text).id;
            let changes = pinned::changes(&marks);
            s.mark(in_view, marks.into_iter().map(|m| LineMark { by, ..m }).collect(), &job.lines, by);
            let m = s.messages.last_mut().expect("just added");
            m.changes = done.changes;
            m.known = known;
            m.doubts = doubts;
            m.agenda = did;
            if changes || !done.touched.is_empty() || !before.is_empty() {
                s.can_undo(by, day, done.touched, before);
            }
            Ok(())
        })
    }

    /// Keeps how the answer is going and tells the page. What it has spent goes to Activity.
    fn follow(&self, app: &AppHandle, agent: ChatAgent, live: Live) {
        static LAST: Mutex<Option<Instant>> = Mutex::new(None);
        if let Live::Used(model, c) = live {
            app.state::<Arc<Core>>().chat_spent(agent.id(), model, &c);
            crate::engine::push_state(app);
            return;
        }
        if let Live::Permit(p, yes) = live {
            *yes = self.allowed(p, || {
                self.push(app);
                if !crate::ui::chat_in_view(app) {
                    let title = if es() { format!("{} necesita tu permiso", agent.name()) } else { format!("{} needs your permission", agent.name()) };
                    crate::notify::show(
                        app,
                        &title,
                        if p.why.is_empty() { tr("Open the chat to see what for.", "Abre el chat para ver para qué.") } else { &p.why },
                        crate::ui::CHAT,
                    );
                }
            });
            self.push(app);
            return;
        }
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
            Live::Step(mut s) => {
                if Path::new(&s.detail).starts_with(&self.images) {
                    s.detail = tr("the image", "la imagen").into();
                }
                n.step = Some(s);
                now = true;
            }
            Live::Used(..) | Live::Permit(..) => {}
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
        let area = job.by.area.as_ref().map(|a| folder_of(root, &a.name).unwrap_or_else(|| a.name.clone())).unwrap_or_default();
        let folder = format!("{}/{}", filing::meetings_folder(&notes, &area), shown(day));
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
                let t = speech.transcribe(audio, &notebook::names(&notes, 220), &|pid| self.follow(app, job.by.agent, Live::Started(pid)), &|p| {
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

/// The main folder of the notes with the name of an area.
fn folder_of(root: &Path, area: &str) -> Option<String> {
    notebook::main_folders(root).into_iter().find(|f| notebook::fold(f) == notebook::fold(area))
}

// ---------------- a note in the window ----------------

fn read_note(root: &Path, name: &str) -> Result<NoteText> {
    let notes = notebook::read(root);
    let Some((file, path)) = notebook::find(&notes, name).and_then(|n| notebook::place(root, &n.path)) else {
        crate::bail!("{}: {name}", tr("There is no single note with that name", "No hay una sola nota con ese nombre"));
    };
    Ok(NoteText { text: notebook::Text::load(&file)?.text, path })
}

fn save_note(root: &Path, path: &str, text: &str, was: &str) -> Result<NoteText> {
    let Some((file, path)) = notebook::place(root, path).filter(|p| p.0.is_file()) else {
        crate::bail!("{}", tr("That note is no longer there", "Esa nota ya no está ahí"));
    };
    let mut t = notebook::Text::load(&file)?;
    if t.text != was {
        crate::bail!(
            "{}",
            tr(
                "The note has changed since you opened it. Copy what you wrote and open it again.",
                "La nota cambió desde que la abriste. Copia lo que escribiste y ábrela de nuevo."
            )
        );
    }
    t.text = text.replace("\r\n", "\n");
    t.save(&file)?;
    Ok(NoteText { path, text: t.text })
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

    #[test]
    fn a_notice_says_what_matters_and_not_its_title() {
        assert_eq!(first_line("## This week\n\nAbout **3 h** in all.\n"), "About 3 h in all.");
        assert_eq!(first_line("## Only a title"), "Only a title");
    }

    fn job(text: &str) -> Job {
        let by = ChatBy { agent: ChatAgent::Claude, account: String::new(), model: String::new(), area: None, mode: ChatMode::Read };
        Job { by, work: Work::Message(text.into()), message: 1, asked: false, lines: Vec::new(), images: Vec::new() }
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
                area: None,
                context,
                machine: "Computer: x\n",
                in_view: "",
                before: "User: hi\n",
                about: "hi",
                pending: &[doubt(7)],
                act: "",
                images: None,
                agenda: "",
                planned: false,
                clock: "14:32",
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
            "is not assigned to Vértice",
            "you can only read, and with another one",
            "User: hi",
            "1. note 7 — Where?",
            &format!("Today is {} {} and it is 14:32.", weekday(day()), shown(day())),
            "(Nothing is planned.)",
            "\"kind\":\"remind\"",
            &shown(day() + Duration::days(7)),
            "<message>\npay tomorrow\n</message>",
            rules_note(),
        ] {
            assert!(s.contains(part), "{part}");
        }
        for not in ["transcript of a recording", "{rules}", "{asked}", "{date_format}", "has not said yet", "count from it"] {
            assert!(!s.contains(not), "{not}");
        }
        // A recording of another day, and no folder for the notes.
        let s = prompt(Some(&notes[..]), day().pred_opt(), true);
        assert!(s.contains("transcript of a recording") && s.contains("<transcript>\npay") && s.contains("count from it. The days after: "));
        assert!(prompt(None, None, false).contains("has not said yet"));
        assert!(prompt(Some(&[]), None, false).contains("there are no notes yet"));
        assert!(!s.contains("has chosen to work with") && !s.contains("<in_view>") && !s.contains("<agenda>"));
    }

    #[test]
    fn what_is_chosen_and_what_is_in_view_go_with_it() {
        let prompt = |folder| {
            Prompt {
                notes: None,
                projects: &[],
                area: Some(Area { name: "Shop", folder, others: ": Home (Garden)" }),
                context: "",
                machine: "",
                in_view: "[AC] **Shop**\n1. pay\n",
                before: "",
                about: "",
                pending: &[],
                act: "You can do things here",
                images: Some(Path::new(r"C:\pics")),
                agenda: "1. Thursday 2026-12-24T15:00 (once) remind: call Ana\n",
                planned: folder.is_none(),
                clock: "14:32",
                day: None,
                today: day(),
                what: "the 1 is done",
                audio: false,
            }
            .text()
        };
        let s = prompt(Some("SHOP"));
        for part in [
            "is of the others: Home (Garden). Its notes",
            "chosen to work with Shop only",
            "in the folder \"SHOP\"",
            "<in_view>\n[AC] **Shop**\n1. pay\n</in_view>",
            "{\"n\":\"15\",\"state\":\"removed\"}",
            r"a file of the folder C:\pics.",
            "You can do things here",
            "do it as said below and do not file it",
        ] {
            assert!(s.contains(part), "{part}");
        }
        assert!(!s.contains("{name}") && !s.contains("{folder}") && prompt(None).contains("a new one goes in \"Shop/\""));
        assert!(s.contains("(once) remind: call Ana") && !s.contains("its time has come"));
        let s = prompt(None);
        assert!(s.contains("its time has come") && s.contains("(once) remind: call Ana") && !s.contains("\"kind\":\"remind\""), "what is planned plans nothing");
        let notes = ["Tasks.md", "SHOP/Till.md", "Home/Garden.md", "Home/In/Pool.md", "Meetings/a.md"].map(|p| Note { path: p.into(), text: String::new(), at: 0 });
        assert_eq!(others(&notes, Some("SHOP"), &["web".into()]), ": Home (Garden, Pool); the projects web");
        assert_eq!(others(&notes[..2], Some("SHOP"), &[]), "");
        // The projects of the group or, if it is only a folder, the ones called like its notes.
        let p = |n: &str| Project { name: n.into(), dirs: vec![Path::new(r"C:\p").join(n)], parts: Vec::new() };
        let split = |group: &[&str], own: &[&str]| {
            let mut all = vec![p("web"), p("garden"), p("till")];
            let area = ChatArea { name: "x".into(), projects: group.iter().map(|g| g.to_string()).collect() };
            let rest = split_projects(&mut all, group.iter().map(|g| p(g)).collect(), &area, &own.iter().map(|o| o.to_string()).collect::<Vec<_>>());
            (all.into_iter().map(|p| p.name).collect::<Vec<_>>().join(" "), rest.join(" "))
        };
        assert_eq!(split(&["web", "till"], &["Garden"]), ("web till".into(), "garden".into()));
        assert_eq!(split(&[], &["Garden"]), ("garden".into(), "web till".into()));
        assert_eq!(split(&[], &["Other"]), ("web garden till".into(), String::new()));
        let mut mine: Vec<Note> = notes.into();
        mine[0].text = "- **Garden:** water\n- **Till:** open\n- web: publish\n- pay".into();
        mine[2].path = "Home/Garden - Pool.md".into();
        only_of(&mut mine, "SHOP", &["till".into()], &["web".into()]);
        assert_eq!(mine.iter().map(|n| n.path.as_str()).collect::<Vec<_>>(), ["Tasks.md", "SHOP/Till.md"]);
        assert_eq!(mine[0].text, "- **Till:** open\n- pay");
        let dir = std::env::temp_dir().join(format!("vertice-areas-{}", std::process::id()));
        for d in ["Café", "SHOP", ".obsidian"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        assert_eq!(notebook::main_folders(&dir), ["Café", "SHOP"]);
        assert_eq!((folder_of(&dir, "cafe").as_deref(), folder_of(&dir, "Home")), (Some("Café"), None));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// It travels as an argument, and a .cmd cannot take more.
    #[test]
    fn what_it_is_told_first_fits_a_cmd_file() {
        for s in [SYSTEM, SYSTEM_ACT] {
            assert!(!s.contains(['"', '\n', '\r']));
        }
        // By its beginning, the chat's own questions are left out of what the agents are doing.
        assert_eq!(SYSTEM[..60], SYSTEM_ACT[..60]);
    }

    #[test]
    fn what_is_being_answered_is_not_told_as_done() {
        let mut s = Saved::default();
        let ids: Vec<i64> = ["first", "second", "third"].map(|t| s.push(ChatRole::User, t.into()).id).into();
        s.push(ChatRole::Agent, "It is so.".into()).changes = vec![change("- [ ] first")];
        s.push(ChatRole::Error, "no".into());
        s.push(ChatRole::Agent, String::new()).undone = true;
        assert_eq!(s.before(ids[1], 0), "User: first\nYou: It is so.\nFiled in Tasks.md: - [ ] first\nYou filed or changed something that the user has undone.\n");
        assert_eq!((s.last_said(ids[1]).as_str(), s.last_said(ids[0]).as_str()), ("first", ""));
        assert_eq!((s.about(ids[1]).as_str(), s.about(s.last_id + 1).contains("Tasks.md - [ ] first"), s.about(s.last_id + 1).contains("It is so")), ("first", true, false));
        for _ in 0..30 {
            s.push(ChatRole::Agent, "x".repeat(9000));
        }
        assert!(s.before(ids[2], 0).len() < BEFORE_MAX);
    }

    const LIST: &str = "To do:\n1. pay\n2. call Ana\n3. ship";

    #[test]
    fn an_answer_to_go_through_stays_in_view() {
        let mut s = Saved::default();
        s.push(ChatRole::Agent, "- one\n- two".into());
        s.keep_in_view();
        assert_eq!(s.pinned, 0, "nothing to go through");
        let list = s.push(ChatRole::Agent, LIST.into()).id;
        s.push(ChatRole::Agent, String::new()).changes = vec![change("a")];
        s.keep_in_view();
        assert_eq!(s.pinned, list);
        // They ask for a better one before starting with it.
        let list = s.push(ChatRole::Agent, LIST.into()).id;
        s.keep_in_view();
        assert_eq!(s.pinned, list);
        // Once started, another list of the same day does not take its place, nor do old messages
        // take it away.
        s.mark(list, Vec::new(), &[ChatLine { message: list, line: 1 }], 1);
        let other = s.push(ChatRole::Agent, LIST.into()).id;
        s.keep_in_view();
        for _ in 0..MAX_MESSAGES + 5 {
            s.push(ChatRole::User, "x".into());
        }
        assert!(s.pinned == list && s.messages.len() == MAX_MESSAGES && s.in_view().is_some());
        // Taken away, it does not come back; one of another day gives way.
        let other = s.push(ChatRole::Agent, LIST.into()).id.max(other);
        s.messages[0].at -= 2 * 86_400_000;
        s.keep_in_view();
        assert_eq!(s.pinned, other);
        (s.pinned, s.unpinned) = (0, other);
        s.keep_in_view();
        assert_eq!(s.pinned, 0);
        // Put there by hand, it stays without having started and whatever the day.
        (s.pinned, s.by_hand, s.unpinned) = (list, true, 0);
        s.keep_in_view();
        assert_eq!(s.pinned, list);
    }

    #[test]
    fn a_line_changes_where_it_is_and_goes_back() {
        let mut s = Saved::default();
        s.pinned = s.push(ChatRole::Agent, LIST.into()).id;
        let id = s.pinned;
        let m = s.push(ChatRole::User, "on Friday".into());
        m.quote = "pay".into();
        let now = m.id + 1;
        let marks = |s: &Saved| s.in_view().unwrap().marks.iter().map(|m| (m.line, m.state)).collect::<Vec<_>>();
        let changed = LineMark { line: 1, state: LineState::Changed, text: "pay on Friday".into(), by: 7, to: None, first: false };
        s.mark(id, vec![changed], &[ChatLine { message: id, line: 1 }, ChatLine { message: id, line: 2 }, ChatLine { message: 5, line: 3 }], 7);
        assert_eq!(marks(&s), [(1, LineState::Changed), (2, LineState::Answered)]);
        // It goes on its own, not again among the messages, and what is replied to goes with the reply.
        let before = s.before(now, id);
        assert!(before.starts_with("You: (what is in <in_view>)\nUser: ") && before.contains("«pay»:\non Friday"), "{before}");
        assert!(about_lines("pay\nship", "on Friday").ends_with(":\n- «pay»\n- «ship»\n\non Friday") && about_lines("", "hi") == "hi");
        assert!(s.before(now, 0).contains("2. call Ana") && s.last_said(now).contains("pay"));
        s.messages[0].marks.retain(|m| m.by != 7);
        assert!(marks(&s).is_empty());
    }

    /// The conversation of the version before must not be lost.
    #[test]
    fn what_was_kept_before_is_still_read() {
        let old = r#"{"messages":[{"id":1,"role":"agent","text":"hi","at":1,"changes":[],"known":[],"doubts":0,"can_undo":false,"undone":false,"stopped":false,"can_retry":false,"settings":false}],
            "failed":[[1,{"by":{"agent":"claude","account":"","model":""},"work":{"Message":"x"},"message":1,"asked":false}]]}"#;
        let s: Saved = serde_json::from_str(old).unwrap();
        assert!(s.messages.len() == 1 && s.failed.len() == 1 && s.pinned == 0);
    }

    #[test]
    fn a_note_is_read_and_changed_in_the_window() {
        let dir = std::env::temp_dir().join(format!("vertice-note-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Work")).unwrap();
        std::fs::write(dir.join("Work").join("Shop.md"), "\u{feff}# Shop\r\n- [ ] pay\r\n").unwrap();
        let n = read_note(&dir, "shop").unwrap();
        assert_eq!((n.path.as_str(), n.text.as_str()), ("Work/Shop.md", "# Shop\n- [ ] pay\n"));
        assert!(read_note(&dir, "nothing").is_err());
        // By its name, but always one of the folder.
        assert_eq!(read_note(&dir, "../Shop").unwrap(), n);
        let done = save_note(&dir, &n.path, "# Shop\n- [x] pay\n", &n.text).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("Work").join("Shop.md")).unwrap(), "\u{feff}# Shop\r\n- [x] pay\r\n");
        // It changed meanwhile, it is not there or it is out of the folder.
        assert!(save_note(&dir, &n.path, "mine", &n.text).is_err() && read_note(&dir, "Shop").unwrap() == done);
        assert!(save_note(&dir, "Work/New.md", "x", "").is_err() && save_note(&dir, "../x.md", "x", "").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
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
    fn what_the_agent_asks_for_waits_for_the_user() {
        let dir = std::env::temp_dir().join(format!("vertice-permit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let c = Chat::load(&dir);
        let p = ChatPermit { id: 0, kind: permit::PermitKind::Run, why: "Cleans".into(), place: String::new(), what: "rm x".into() };
        // `with` is what the user does when they see it.
        let ask = |with: &(dyn Fn(i64) + Sync)| {
            let shown = std::sync::atomic::AtomicBool::new(false);
            let yes = c.allowed(&p, || {
                shown.store(true, Ordering::Relaxed);
                let id = lock(&c.now).permit.as_ref().map_or(-1, |p| p.id);
                with(id);
            });
            assert!(lock(&c.now).permit.is_none());
            (yes, shown.into_inner())
        };
        lock(&c.now).busy = true;
        assert_eq!(ask(&|id| c.permit(id, PermitAnswer::Yes)), (true, true));
        assert_eq!(ask(&|id| c.permit(id, PermitAnswer::No)), (false, true));
        // The answer to another one, or a second one, does not count.
        let late = |id: i64| {
            c.permit(id - 1, PermitAnswer::Yes);
            assert!(lock(&c.now).permit.is_some());
            c.permit(id, PermitAnswer::No);
            c.permit(id, PermitAnswer::Yes);
        };
        assert_eq!(ask(&late), (false, true));
        // From another thread, as it is.
        std::thread::scope(|s| {
            let user = s.spawn(|| loop {
                let id = lock(&c.now).permit.as_ref().map(|p| p.id);
                if let Some(id) = id {
                    break c.permit(id, PermitAnswer::All);
                }
                std::thread::yield_now();
            });
            assert_eq!(ask(&|_| {}), (true, true));
            user.join().unwrap();
        });
        assert_eq!(ask(&|_| {}), (true, false), "the rest of the answer goes without asking");
        lock(&c.now).all = false;
        assert_eq!(ask(&|_| c.stop()), (false, true));
        assert_eq!(ask(&|_| {}), (false, false), "it is stopped");
        std::fs::remove_dir_all(&dir).unwrap();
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
    fn lines_taken_out_come_back_without_touching_the_notes() {
        let dir = std::env::temp_dir().join(format!("vertice-undo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // With no folder for the notes: there is nothing of theirs to put back.
        let c = Chat::load(&dir);
        let by = c
            .edit(|s| {
                s.pinned = s.push(ChatRole::Agent, LIST.into()).id;
                let (id, by) = (s.pinned, s.push(ChatRole::Agent, "Done.".into()).id);
                let marks = pinned::read(&[serde_json::json!({"n": 1, "state": "removed"}), serde_json::json!({"n": 3, "to": 2, "at": "start"})], LIST, &[], by);
                assert!(pinned::changes(&marks));
                s.mark(id, marks, &[], by);
                s.can_undo(by, day(), Vec::new(), Vec::new());
                Ok(by)
            })
            .unwrap();
        let agenda = Agenda::load(&dir);
        let now = || lock(&c.saved).in_view().map(|m| pinned::arranged(&m.text, &m.marks).map(|a| a.text)).unwrap();
        assert_eq!(now().as_deref(), Some("To do:\n3. ship\n2. call Ana"));
        c.undo(&agenda, by).unwrap();
        assert_eq!(now(), None);
        assert!(lock(&c.saved).messages.iter().any(|m| m.id == by && m.undone && !m.can_undo) && c.undo(&agenda, by).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_notice_says_what_came_of_a_message() {
        let mut s = Saved::default();
        let told = |s: &Saved, id| s.told(id, "Codex").unwrap();
        let id = s.push(ChatRole::User, "where is it?".into()).id;
        assert!(s.told(id, "Codex").is_none(), "not answered");
        s.push(ChatRole::Agent, "\n## Where\n\nIn **[the till](https://a.b/c)**\n\nmore".into());
        assert_eq!(told(&s, id), ("Codex has answered".into(), "In the till".into()));
        let id = s.push(ChatRole::User, "pay".into()).id;
        let m = s.push(ChatRole::Agent, String::new());
        (m.changes, m.doubts) = (vec![change("- [ ] pay the `rent`")], 2);
        assert_eq!(told(&s, id), ("Noted".into(), "pay the rent → Tasks\nQuestions for the end: 2".into()));
        let id = s.push(ChatRole::User, "remind me".into()).id;
        let item =
            AgendaItem { id: 1, kind: AgendaKind::Remind, text: "call Ana".into(), at: "2020-01-01T10:00".into(), every: Default::default(), days: Vec::new(), day: 0, area: None };
        s.push(ChatRole::Agent, String::new()).agenda = vec![AgendaChange { did: AgendaDid::Added, item }];
        assert_eq!(told(&s, id), ("In the agenda".into(), "call Ana (Wednesday 2020-01-01 at 10:00)".into()));
        let m = s.push(ChatRole::User, "tell me what is not pushed".into());
        m.planned = Some(AgendaKind::Do);
        let id = m.id;
        s.fail("no network".into(), job("x"));
        assert_eq!(told(&s, id), ("It could not be done: tell me what is not pushed".into(), "no network".into()));
        s.push(ChatRole::Agent, "Two projects.".into());
        assert_eq!(told(&s, id).0, "⏰ tell me what is not pushed");
        assert_eq!(monday(day()), NaiveDate::from_ymd_opt(2026, 12, 21).unwrap());
    }

    #[test]
    fn a_folder_starts_with_rules_and_keeps_its_own() {
        let dir = std::env::temp_dir().join(format!("vertice-rules-{}", std::process::id()));
        let [data, new, own] = ["data", "new", "own"].map(|d| dir.join(d));
        for d in [&data, &new, &own] {
            std::fs::create_dir_all(d).unwrap();
        }
        let c = Chat::load(&data);
        c.set_place(&new).unwrap();
        let rules = new.join(rules_note());
        assert!(std::fs::read_to_string(&rules).unwrap().contains("11.1"));
        // It is sent with every message, whatever it is about.
        assert!(notebook::digest(&notebook::read(&new), "hi", DIGEST_MAX, log_folder()).contains("11.1"));
        // Theirs stay, in whatever language, and one they delete does not come back.
        std::fs::write(own.join("Reglas de mis notas.md"), "- mine").unwrap();
        c.set_place(&own).unwrap();
        assert_eq!((std::fs::read_dir(&own).unwrap().count(), std::fs::read_to_string(own.join("Reglas de mis notas.md")).unwrap().as_str()), (1, "- mine"));
        std::fs::remove_file(own.join("Reglas de mis notas.md")).unwrap();
        c.set_place(&own).unwrap();
        assert_eq!(std::fs::read_dir(&own).unwrap().count(), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn images_are_kept_while_a_message_has_them() {
        let dir = std::env::temp_dir().join(format!("vertice-images-{}", std::process::id()));
        let url = |b: &[u8]| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b));
        let (name, bytes) = read_image(&url(b"\x89PNG\r\n")).unwrap();
        assert!(name.ends_with(".png") && name.len() == 20 && bytes == b"\x89PNG\r\n");
        // What it is said to be does not count.
        for bad in [url(b"MZ\x90"), url(b""), "data:image/png;base64,***".into(), "x".into()] {
            assert!(read_image(&bad).is_err(), "{bad}");
        }
        let mut s = Saved::default();
        s.push(ChatRole::User, String::new()).images = vec![name.clone()];
        assert_eq!(s.last_said(i64::MAX), format!("[image: {name}]"));
        assert_eq!(with_images("what is it?", &["a.png".into(), "b.png".into()]), "what is it?\n[image: a.png]\n[image: b.png]");
        write_atomic(&dir.join("chat.json"), &serde_json::to_vec(&s).unwrap()).unwrap();
        for f in [name.as_str(), "old.png"] {
            write_atomic(&dir.join("chat-images").join(f), &bytes).unwrap();
        }
        let c = Chat::load(&dir);
        assert!(c.image(&name).unwrap().starts_with("data:image/png;base64,") && c.image("old.png").is_err());
        assert!(c.image("../chat.json").is_err() && c.image("..").is_err());
        c.clear().unwrap();
        assert!(c.image(&name).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_web_links_open() {
        for bad in ["file:///C:/Windows/System32/calc.exe", "calc.exe", "https://a.b/\" & calc", "javascript:alert(1)", "https://", "ms-settings:"] {
            assert!(open_link(bad).is_err(), "{bad}");
        }
    }
}
