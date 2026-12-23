//! What the chat does with the notes: the agent answers with a list of changes, and here each one
//! is checked, written in the folder of the notes (notebook.rs), recorded and, if the user wants,
//! undone. The agent itself neither reads nor writes that folder.
use std::path::Path;

use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::folders::{folder_name, Project};
use crate::i18n::{es, tr};
use crate::notebook::{self, Note, Text};
use crate::speech::Transcript;
use crate::util::{mtime_ms, write_atomic, Result};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum ChangeKind {
    Added,
    Edited,
    Created,
    Moved,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, specta::Type)]
pub struct NoteChange {
    pub kind: ChangeKind,
    /// Path inside the folder of the notes.
    pub file: String,
    pub text: String,
    /// Name of the added project it belongs to, "" for none.
    pub project: String,
}

/// Something that was already in the notes.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, specta::Type)]
pub struct NoteKnown {
    pub file: String,
    pub text: String,
    pub done: bool,
}

/// A file as a change found it and as it left it ("" fingerprint: it was not there).
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Touched {
    pub path: String,
    pub before: Option<String>,
    pub after: Option<String>,
    /// What was written and what was there instead ("": nothing), to undo only that if the
    /// file has changed since.
    #[serde(default)]
    pub swaps: Vec<(String, String)>,
}

// ---------------- what the agent answers ----------------

#[derive(Deserialize, Default, Debug)]
#[serde(default)]
pub struct Plan {
    pub changes: Vec<Op>,
    pub known: Vec<Known>,
    pub doubts: Vec<Doubt>,
    /// Numbers of the pending questions that the user has answered.
    pub answered: Vec<usize>,
    /// The user has nothing more to write down for now.
    pub end: bool,
    /// Day of the notes, if it is not today.
    pub date: String,
    /// Of a recording.
    pub summary: String,
    /// What becomes of the lines of the answer in view (pinned.rs).
    pub lines: Vec<serde_json::Value>,
    /// What is planned for later, or no longer (agenda.rs).
    pub agenda: Vec<serde_json::Value>,
}

#[derive(Deserialize, Default, Debug, Clone)]
#[serde(default)]
pub struct Op {
    pub op: String,
    pub file: String,
    pub section: String,
    pub top: bool,
    pub text: String,
    pub old: String,
    pub new: String,
    pub to: String,
    pub project: String,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default)]
pub struct Known {
    pub file: String,
    pub text: String,
    pub done: bool,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default)]
pub struct Doubt {
    pub note: String,
    pub question: String,
    pub options: Vec<String>,
}

const BLOCK: &str = "<notes>";

/// What an answer says and what it leaves to file: nothing, a plan, or something that is not one.
pub fn read_answer(text: &str) -> (String, Option<Result<Plan>>) {
    let object = |s: &str| s.find('{').zip(s.rfind('}')).and_then(|(a, b)| serde_json::from_str::<Plan>(s.get(a..=b)?).ok());
    let bad = || tr("The agent's answer could not be understood.", "No se entendió la respuesta del agente.").into();
    if let Some((said, rest)) = text.split_once(BLOCK) {
        let (block, after) = rest.split_once("</notes>").unwrap_or((rest, ""));
        let said = format!("{}\n\n{}", said.trim(), after.trim()).trim().to_string();
        return (said, Some(object(block).ok_or_else(bad)));
    }
    // The object alone, without its marks.
    let bare = text.trim().trim_start_matches("```json").trim_start_matches("```").trim_start();
    if bare.starts_with('{') && ["\"changes\"", "\"known\"", "\"doubts\"", "\"lines\"", "\"agenda\""].iter().any(|k| bare.contains(k)) {
        return (String::new(), Some(object(bare).ok_or_else(bad)));
    }
    (text.trim().to_string(), None)
}

/// The part of an unfinished answer that is for the user, and whether what to file has begun.
pub fn readable(partial: &str) -> (&str, bool) {
    if let Some((said, _)) = partial.split_once(BLOCK) {
        return (said.trim_end(), true);
    }
    if partial.trim_start().starts_with(['{']) {
        return ("", true);
    }
    // The mark may be half written.
    let cut = (1..BLOCK.len()).rev().find(|&n| partial.ends_with(&BLOCK[..n])).unwrap_or(0);
    (&partial[..partial.len() - cut], false)
}

/// The day as the user reads it.
pub fn shown(d: NaiveDate) -> String {
    d.format(if es() { "%d-%m-%Y" } else { "%Y-%m-%d" }).to_string()
}

pub fn weekday(d: NaiveDate) -> &'static str {
    let i = d.weekday().num_days_from_monday() as usize;
    if es() {
        ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"][i]
    } else {
        ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"][i]
    }
}

pub fn rules_note() -> &'static str {
    tr("Rules for my notes.md", "Reglas de mis notas.md")
}

/// The rules a folder starts with, for the user to see and change. They are the ones the chat
/// follows anyway (chat.rs, `RULES`): there is no rule here that is not there. One the user
/// already has, in either language, is left as it is.
pub fn start_rules(root: &Path) -> Result<()> {
    if ["Rules for my notes.md", "Reglas de mis notas.md"].iter().any(|n| root.join(n).exists()) {
        return Ok(());
    }
    let text = tr(
        "# Rules for my notes

The chat follows them. These are the ones it starts with: change them or add your own, here or by telling the chat (\"from now on…\"). What this note says wins.

## When answering

- Lists are numbered, and the numbers do not start again in each section.
- When I choose points of a list or say their number, answer with those same numbers. Never number them again from 1.
- What has to be told apart inside a point has its number first: 11.1, 11.2.
- While a list is pinned at the top, any other goes with letters: a, b, c.

## When filing

- A task without a date is for today.
- What is urgent goes first, with 🔴.
- What is already noted is not noted again: it is updated.
- What is not clear is asked at the end, not guessed.
",
        "# Reglas de mis notas

El chat las sigue. Estas son las que trae de inicio: cámbialas o agrega las tuyas, aquí o diciéndoselo al chat («a partir de ahora…»). Lo que diga esta nota manda.

## Al responder

- Las listas van numeradas, y los números no vuelven a empezar en cada sección.
- Cuando elija puntos de una lista o diga su número, contestar con esos mismos números. Nunca volver a numerarlos desde el 1.
- Lo que haya que distinguir dentro de un punto lleva su número delante: 11.1, 11.2.
- Mientras haya una lista fijada arriba, cualquier otra va con letras: a, b, c.

## Al guardar

- Una tarea sin fecha es para hoy.
- Lo urgente va primero, con 🔴.
- Lo que ya está anotado no se repite: se actualiza.
- Lo que no quede claro se pregunta al final, no se adivina.
",
    );
    Text::new(text).save(&root.join(rules_note()))?;
    Ok(())
}

/// Folder of the record of each session.
pub fn log_folder() -> &'static str {
    tr("Note sessions", "Sesiones de notas")
}

pub fn parse_day(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok().filter(|d| (2000..2100).contains(&d.year()))
}

// ---------------- making the changes ----------------

pub struct Done {
    pub changes: Vec<NoteChange>,
    /// What could not be done, to ask about it.
    pub doubts: Vec<Doubt>,
    pub touched: Vec<Touched>,
}

fn print_of(text: &str) -> String {
    sha1_smol::Sha1::from(text.as_bytes()).digest().to_string()
}

pub fn raw(file: &Path) -> Option<String> {
    std::fs::read(file).ok().and_then(|b| String::from_utf8(b).ok())
}

/// Without the mark of its list or its task.
fn plain(text: &str) -> &str {
    let t = text.trim();
    ["- [ ] ", "- [x] ", "- [X] ", "- ", "* "].iter().find_map(|m| t.strip_prefix(m)).unwrap_or(t)
}

/// "…, noted on such a day", for what goes among things of other days.
fn with_day(text: &str, day: NaiveDate) -> String {
    let mark = format!(" _({} ", tr("noted", "anotado"));
    if text.contains(&mark) {
        return text.trim_end().into(); // moved from another place, with its own day
    }
    let mark = format!("{mark}{})_", shown(day));
    match text.split_once('\n') {
        Some((first, rest)) => format!("{}{mark}\n{rest}", first.trim_end()),
        None => format!("{}{mark}", text.trim_end()),
    }
}

/// What cannot be written the way it was asked.
fn unclear(op: &Op, why: String) -> Doubt {
    let note = [&op.text, &op.new, &op.old, &op.to].into_iter().find(|t| !t.trim().is_empty()).cloned().unwrap_or_default();
    Doubt { note: plain(&note).to_string(), question: why, options: Vec::new() }
}

pub fn apply(root: &Path, notes: &[Note], ops: &[Op], day: NaiveDate, projects: &[Project]) -> Done {
    let mut done = Done { changes: Vec::new(), doubts: Vec::new(), touched: Vec::new() };
    let names: Vec<String> = projects.iter().flat_map(|p| std::iter::once(p.name.clone()).chain(p.parts.iter().map(|d| folder_name(d)))).collect();
    for op in ops {
        let project = names.iter().find(|n| !op.project.is_empty() && notebook::fold(n) == notebook::fold(&op.project)).cloned().unwrap_or_default();
        match change(root, notes, op, day, &mut done.touched) {
            Ok((kind, file, text)) => done.changes.push(NoteChange { kind, file, text, project }),
            Err(why) => done.doubts.push(unclear(op, why.0)),
        }
    }
    // A fingerprint of each file as it ended, to know later whether it is still that.
    for t in &mut done.touched {
        t.after = notebook::place(root, &t.path).and_then(|(f, _)| raw(&f)).map(|s| print_of(&s));
    }
    done
}

fn change(root: &Path, notes: &[Note], op: &Op, day: NaiveDate, touched: &mut Vec<Touched>) -> Result<(ChangeKind, String, String)> {
    let known = notebook::find(notes, &op.file).map(|n| n.path.clone());
    let Some((file, rel)) = notebook::place(root, known.as_deref().unwrap_or(&op.file)) else {
        crate::bail!("{}", tr("Which note does this go in?", "¿En qué nota va esto?"));
    };
    let before = if file.exists() {
        Some(raw(&file).ok_or(if es() { format!("No se pudo leer «{rel}». ¿Dónde va esto?") } else { format!("\"{rel}\" could not be read. Where does this go?") })?)
    } else {
        None
    };
    let mut remember = |path: &str, before: &Option<String>, swap: (&str, &str)| {
        let i = touched.iter().position(|t| t.path == path).unwrap_or_else(|| {
            touched.push(Touched { path: path.into(), before: before.clone(), after: None, swaps: Vec::new() });
            touched.len() - 1
        });
        touched[i].swaps.push((swap.0.into(), swap.1.into()));
    };
    let ask = |en: String, es_text: String| if es() { es_text } else { en };
    match op.op.as_str() {
        "task" | "note" => {
            let text = op.text.trim();
            if text.is_empty() {
                crate::bail!("{}", tr("What had to be written here?", "¿Qué había que escribir aquí?"));
            }
            let title = format!("{} {}", tr("Notes of", "Notas del"), shown(day));
            let mut t = if before.is_some() {
                Text::load(&file)?
            } else {
                let name = rel.rsplit('/').next().unwrap_or(&rel);
                Text::new(&format!("# {}\n", name.rsplit_once('.').map_or(name, |x| x.0)))
            };
            let dated = with_day(text, day);
            let task = op.op == "task";
            let in_place = if task || !op.section.trim().is_empty() { notebook::insert(&t.text, &op.section, &dated, op.top) } else { None };
            let mut written = dated.as_str();
            t.text = match in_place {
                Some(done) => done,
                // The section is not there: a task gets it, so it stays among the tasks.
                None if task => format!("{}\n\n## {}\n\n{dated}\n", t.text.trim_end(), op.section.rsplit(" > ").next().unwrap_or(&op.section).trim()),
                None => {
                    written = text;
                    notebook::insert_dated(&t.text, &title, &shown(day), text)
                }
            };
            remember(&rel, &before, (written, ""));
            t.save(&file)?;
            Ok((if before.is_some() { ChangeKind::Added } else { ChangeKind::Created }, rel, text.to_string()))
        }
        "edit" => {
            let missing =
                || ask(format!("I did not find the line to change in \"{rel}\". Which one is it?"), format!("No encontré en «{rel}» la línea que hay que cambiar. ¿Cuál es?"));
            if before.is_none() {
                return Err(missing().into());
            }
            let mut t = Text::load(&file)?;
            t.text = notebook::replace(&t.text, &op.old, &op.new).ok_or_else(missing)?;
            remember(&rel, &before, (&op.new, &op.old));
            t.save(&file)?;
            // Only what is new, when it was written around what was there.
            let fresh: Vec<&str> = op.new.trim().lines().filter(|l| !op.old.lines().any(|o| o.trim() == l.trim())).collect();
            let text = match (op.new.trim(), fresh.is_empty()) {
                ("", _) => format!("~~{}~~", plain(&op.old)),
                (all, true) => all.to_string(),
                _ => fresh.join("\n"),
            };
            Ok((ChangeKind::Edited, rel, text))
        }
        "move" => {
            let to = notebook::place(root, &op.to);
            let Some((target, to)) = to.filter(|t| !t.0.exists() && before.is_some()) else {
                return Err(
                    ask(format!("\"{rel}\" could not be moved to \"{}\". Where does it go?", op.to), format!("No se pudo mover «{rel}» a «{}». ¿A dónde va?", op.to)).into()
                );
            };
            let name = |p: &str| p.rsplit('/').next().unwrap_or(p).to_string();
            if name(&rel) != name(&to) && notebook::linked(notes, name(&rel).trim_end_matches(".md")) {
                return Err(ask(
                    format!("Other notes link to \"{rel}\" by its name: it can be moved, but not renamed. Leave it with its name?"),
                    format!("Otras notas enlazan a «{rel}» por su nombre: se puede mover, pero no renombrar. ¿Lo dejo con su nombre?"),
                )
                .into());
            }
            if let Some(dir) = target.parent() {
                std::fs::create_dir_all(dir)?;
            }
            remember(&rel, &before, ("", ""));
            remember(&to, &None, ("", ""));
            std::fs::rename(&file, &target)?;
            Ok((ChangeKind::Moved, to, rel))
        }
        _ => Err(tr("Where does this go?", "¿Dónde va esto?").into()),
    }
}

/// Puts the files back. If one has changed since, only what was written then is taken out of it;
/// when that is no longer there, nothing is changed in any.
pub fn put_back(root: &Path, touched: &[Touched]) -> Result<()> {
    let mut files = Vec::new();
    for t in touched {
        let Some((file, _)) = notebook::place(root, &t.path) else { crate::bail!("{}: {}", tr("Not found", "No se encontró"), t.path) };
        if raw(&file).map(|s| print_of(&s)) != t.after {
            let without = |mut now: Text| {
                now.text = t.swaps.iter().rev().try_fold(now.text, |text, (new, old)| notebook::replace(&text, new, old))?;
                Some(now.bytes())
            };
            if let Some(bytes) = Text::load(&file).ok().and_then(without) {
                files.push((file, Some(bytes)));
                continue;
            }
            if es() {
                crate::bail!("«{}» cambió después: deshazlo a mano para no perder lo nuevo.", t.path);
            }
            crate::bail!("\"{}\" has changed since: undo it by hand so nothing new is lost.", t.path);
        }
        files.push((file, t.before.clone().map(String::into_bytes)));
    }
    for (file, before) in files {
        match before {
            Some(text) => write_atomic(&file, &text)?,
            None => {
                if file.exists() {
                    std::fs::remove_file(&file)?;
                }
            }
        }
    }
    Ok(())
}

// ---------------- the record of the session ----------------

/// How a note is named in the record: a link where the app of the folder understands them.
fn link(root: &Path, file: &str) -> String {
    let path = file.trim_end_matches(".md");
    let stem = path.rsplit('/').next().unwrap_or(path);
    // There is one in every folder: its name alone would lead to any of them.
    let stem = if ["readme", "index"].contains(&notebook::fold(stem).as_str()) { path } else { stem };
    if notebook::has_links(root) {
        format!("[[{stem}]]")
    } else {
        format!("`{file}`")
    }
}

/// What the user wrote, word for word, and where each thing went. If something is filed badly,
/// it is still here.
pub fn write_log(root: &Path, day: NaiveDate, said: &str, changes: &[NoteChange], known: &[NoteKnown], doubts: &[Doubt]) -> Result<()> {
    let one = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut b = format!("## {}\n\n{}\n", chrono::Local::now().format("%H:%M"), said.trim().lines().map(|l| format!("> {l}")).collect::<Vec<_>>().join("\n"));
    b.push('\n');
    for c in changes {
        let what = match c.kind {
            ChangeKind::Added => tr("Added to", "Agregado en"),
            ChangeKind::Edited => tr("Changed in", "Cambiado en"),
            ChangeKind::Created => tr("New note", "Nota nueva"),
            ChangeKind::Moved => tr("Moved", "Movida"),
        };
        b += &format!("- {what} {}: {}\n", link(root, &c.file), one(plain(&c.text)));
    }
    for k in known {
        b += &format!(
            "- {} {}: {}\n",
            if k.done { tr("Already done, in", "Ya estaba hecho, en") } else { tr("Already in", "Ya estaba en") },
            link(root, &k.file),
            one(plain(&k.text))
        );
    }
    for d in doubts {
        b += &format!("- {}: {} — {}\n", tr("To ask", "Por preguntar"), one(&d.note), one(&d.question));
    }
    add_to_log(root, day, &b)
}

/// What was written in the notes through the chat from one day to another.
pub fn logs(root: &Path, from: NaiveDate, to: NaiveDate) -> String {
    let mut s = String::new();
    for d in from.iter_days().take_while(|d| *d <= to).take(62) {
        if let Some(t) = raw(&root.join(log_folder()).join(format!("{}.md", shown(d)))) {
            s += notebook::clip(t.trim(), 4000);
            s += "\n\n";
        }
    }
    notebook::hide_secrets(notebook::clip(&s, 16_000))
}

pub fn add_to_log(root: &Path, day: NaiveDate, block: &str) -> Result<()> {
    let rel = format!("{}/{}.md", log_folder(), shown(day));
    let Some((file, _)) = notebook::place(root, &rel) else { return Ok(()) };
    let mut t = if file.exists() { Text::load(&file)? } else { Text::new(&format!("# {} {}\n", tr("Notes of", "Notas del"), shown(day))) };
    t.text = format!("{}\n\n{block}", t.text.trim_end());
    Ok(t.save(&file)?)
}

// ---------------- recordings ----------------

/// The day of a recording: the one in its name or its folder ("24-11-2026", "2026-11-24",
/// "20261124"), otherwise the one the file was made.
pub fn day_of(audio: &Path) -> Option<NaiveDate> {
    let re = regex_lite::Regex::new(r"(?:^|\D)(?:(\d{4})[-_. ]?(\d{2})[-_. ]?(\d{2})|(\d{2})[-_. ](\d{2})[-_. ](\d{4}))(?:\D|$)").expect("valid regex");
    let names = [audio.file_stem(), audio.parent().and_then(Path::file_name)];
    let ok = |d: &NaiveDate| (2000..2100).contains(&d.year());
    for n in names.into_iter().flatten() {
        let n = n.to_string_lossy().into_owned();
        let Some(c) = re.captures(&n) else { continue };
        let num = |i: usize| c.get(i).and_then(|m| m.as_str().parse::<u32>().ok());
        let day = match (num(1), num(2), num(3), num(4), num(5), num(6)) {
            (Some(y), Some(m), Some(d), ..) => NaiveDate::from_ymd_opt(y as i32, m, d),
            // Day first, or month first when it cannot be otherwise.
            (_, _, _, Some(a), Some(b), Some(y)) => NaiveDate::from_ymd_opt(y as i32, b, a).or_else(|| NaiveDate::from_ymd_opt(y as i32, a, b)),
            _ => None,
        };
        if let Some(d) = day.filter(ok) {
            return Some(d);
        }
    }
    mtime_ms(audio).and_then(chrono::DateTime::from_timestamp_millis).map(|t| t.with_timezone(&chrono::Local).date_naive())
}

/// The folder has recordings, by its name.
pub fn is_meetings(folder: &str) -> bool {
    ["reuniones", "reunion", "meetings", "juntas", "audios", "recordings", "grabaciones"].contains(&notebook::fold(folder).as_str())
}

/// The folder of the recordings: the one there is, or a new one. `area`: the folder it is in, ""
/// for none.
pub fn meetings_folder(notes: &[Note], area: &str) -> String {
    let inside = if area.is_empty() { String::new() } else { format!("{area}/") };
    let there = notes.iter().filter_map(|n| n.path.strip_prefix(&inside)?.split_once('/').map(|p| p.0)).find(|t| is_meetings(t));
    format!("{inside}{}", there.unwrap_or(tr("Meetings", "Reuniones")))
}

fn clock(s: f64) -> String {
    let s = s.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

/// The text by paragraphs of about half a minute, each with its time.
pub fn paragraphs(t: &Transcript) -> String {
    let mut out = String::new();
    let mut from = 0.0;
    let mut text = String::new();
    let mut end = 0.0;
    for p in &t.pieces {
        if !text.is_empty() && (p.end - from > 40.0 || p.start - end > 3.0) {
            out += &format!("**[{} - {}]** {text}\n\n", clock(from), clock(end));
            text.clear();
        }
        if text.is_empty() {
            from = p.start;
        } else {
            text.push(' ');
        }
        text += &p.text;
        end = p.end;
    }
    if !text.is_empty() {
        out += &format!("**[{} - {}]** {text}\n", clock(from), clock(end));
    }
    out
}

/// The note with the text of a recording. What comes after the line is read again if filing it
/// fails.
pub fn transcript(name: &str, day: NaiveDate, seconds: f64, source: &str, text: &str) -> String {
    format!(
        "# {} · {name}\n\n- **{}:** {}\n- **{}:** {}\n- **{}:** `{source}`\n\n{}\n\n---\n\n{text}",
        tr("Transcript", "Transcripción"),
        tr("Date", "Fecha"),
        shown(day),
        tr("Length", "Duración"),
        clock(seconds),
        tr("Recording", "Grabación"),
        tr("Made by a program: it does not say who speaks, and some words may be wrong.", "Hecha por un programa: no dice quién habla y puede haber palabras mal reconocidas."),
    )
}

/// The summary of a recording, next to its text.
pub fn write_summary(root: &Path, folder: &str, name: &str, summary: &str, day: NaiveDate) -> Result<Option<(NoteChange, Touched)>> {
    let title = tr("Summary", "Resumen");
    let Some((file, rel)) = notebook::place(root, &format!("{folder}/{title} - {name}.md")) else { return Ok(None) };
    let before = raw(&file);
    let text = format!("# {title} · {name}\n\n{}: {}\n\n{}\n", tr("Date", "Fecha"), shown(day), summary.trim());
    write_atomic(&file, text.as_bytes())?;
    let change = NoteChange { kind: ChangeKind::Created, file: rel.clone(), text: tr("Summary of the recording", "Resumen de la grabación").into(), project: String::new() };
    Ok(Some((change, Touched { path: rel, before, after: Some(print_of(&text)), swaps: Vec::new() })))
}

/// A name for the files of a recording, from its own.
pub fn file_name(audio: &Path) -> String {
    let stem = audio.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let clean: String = stem.chars().map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { ' ' }).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = clean.chars().take(80).collect();
    if short.trim().is_empty() {
        "audio".into()
    } else {
        short.trim().into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct Tmp(PathBuf);
    impl Tmp {
        fn new(name: &str) -> Self {
            let d = std::env::temp_dir().join(format!("vertice-notes-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(d.join("Work")).unwrap();
            std::fs::write(d.join("Tasks.md"), "# Tasks\n\n## First\n\n- [ ] Call Ana\n\n## Later\n\n- [ ] Paint\n").unwrap();
            std::fs::write(d.join("Work/Shop.md"), "# Shop\n\nIt sells.\n").unwrap();
            Tmp(d)
        }
        fn read(&self, f: &str) -> String {
            std::fs::read_to_string(self.0.join(f)).unwrap_or_default()
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 22).unwrap()
    }

    fn ops(json: &str) -> Vec<Op> {
        read_answer(&format!("Sure!\n<notes>\n```json\n{{\"changes\":{json}}}\n```\n</notes>")).1.expect("a block").expect("a plan").changes
    }

    #[test]
    fn files_and_undoes() {
        let t = Tmp::new("file");
        let before = (t.read("Tasks.md"), t.read("Work/Shop.md"));
        let notes = notebook::read(&t.0);
        let plan = ops(r#"[{"op":"task","file":"Tasks.md","section":"First","top":true,"text":"- [ ] 🔴 Pay","project":"shop"},
                {"op":"note","file":"Shop","text":"- Gift cards"},
                {"op":"edit","file":"Tasks.md","old":"- [ ] Paint","new":"- [x] Paint"},
                {"op":"note","file":"Home/Garden.md","text":"- Roses"}]"#);
        let done = apply(&t.0, &notes, &plan, day(), &[Project { name: "Shop".into(), dirs: Vec::new(), parts: Vec::new() }]);
        assert!(done.doubts.is_empty(), "{:?}", done.doubts);
        let tasks = t.read("Tasks.md");
        assert!(tasks.contains("## First\n\n- [ ] 🔴 Pay _(") && tasks.contains("- [ ] Call Ana") && tasks.contains("- [x] Paint"), "{tasks}");
        assert!(t.read("Work/Shop.md").contains(&format!(" {}\n\n- Gift cards\n", shown(day()))));
        assert!(t.read("Home/Garden.md").starts_with("# Garden\n\n## "));
        assert_eq!(done.changes.iter().map(|c| c.kind).collect::<Vec<_>>(), [ChangeKind::Added, ChangeKind::Added, ChangeKind::Edited, ChangeKind::Created]);
        assert_eq!((done.changes[0].project.as_str(), done.changes[1].project.as_str()), ("Shop", ""));

        put_back(&t.0, &done.touched).unwrap();
        assert_eq!((t.read("Tasks.md"), t.read("Work/Shop.md")), before);
        assert!(!t.0.join("Home/Garden.md").exists());
    }

    #[test]
    fn undoing_never_loses_what_came_after() {
        let t = Tmp::new("later");
        let done = apply(
            &t.0,
            &notebook::read(&t.0),
            &ops(r#"[{"op":"note","file":"Work/Shop.md","text":"- A"},{"op":"task","file":"Tasks.md","section":"Later","text":"- [ ] B"}]"#),
            day(),
            &[],
        );
        // Something else was written after it: only what it did is undone.
        std::fs::write(t.0.join("Tasks.md"), t.read("Tasks.md").replace("- [ ] Call Ana", "- [x] Call Ana\n- [ ] Mine")).unwrap();
        let shop = t.read("Work/Shop.md");
        put_back(&t.0, &done.touched).unwrap();
        let tasks = t.read("Tasks.md");
        assert!(tasks.contains("- [x] Call Ana\n- [ ] Mine") && !tasks.contains("- [ ] B"), "{tasks}");
        assert_eq!(t.read("Work/Shop.md"), "# Shop\n\nIt sells.\n");

        std::fs::write(t.0.join("Work/Shop.md"), shop).unwrap();
        std::fs::write(t.0.join("Tasks.md"), "mine").unwrap();
        assert!(put_back(&t.0, &done.touched).is_err());
        assert_eq!(t.read("Tasks.md"), "mine");
        assert!(t.read("Work/Shop.md").contains("- A"), "all or nothing");
    }

    #[test]
    fn what_cannot_be_done_is_asked() {
        let t = Tmp::new("ask");
        let before = t.read("Tasks.md");
        let plan = ops(r#"[{"op":"edit","file":"Tasks.md","old":"- [ ] Not there","new":"- [x] Not there"},
                {"op":"note","file":"../outside.md","text":"- x"},
                {"op":"note","file":".obsidian/app.md","text":"- y"},
                {"op":"move","file":"Tasks.md","to":"Work/Shop.md"},
                {"op":"delete","file":"Tasks.md"},
                {"op":"note","file":"Work/Shop.md","text":""}]"#);
        let done = apply(&t.0, &notebook::read(&t.0), &plan, day(), &[]);
        assert_eq!((done.changes.len(), done.doubts.len(), done.touched.len()), (0, 6, 0));
        assert_eq!(done.doubts[1].note, "x");
        assert_eq!(t.read("Tasks.md"), before);
        assert!(!t.0.parent().unwrap().join("outside.md").exists());
    }

    #[test]
    fn a_task_makes_its_section_when_it_is_missing() {
        let t = Tmp::new("section");
        apply(&t.0, &notebook::read(&t.0), &ops(r#"[{"op":"task","file":"Tasks.md","section":"Home > Garden","text":"- [ ] Water"}]"#), day(), &[]);
        assert!(t.read("Tasks.md").contains("- [ ] Paint\n\n## Garden\n\n- [ ] Water _("), "{}", t.read("Tasks.md"));
    }

    #[test]
    fn moves_a_note_but_does_not_break_links() {
        let t = Tmp::new("move");
        std::fs::write(t.0.join("Index.md"), "See [[Shop]]").unwrap();
        let notes = notebook::read(&t.0);
        let renamed = apply(&t.0, &notes, &ops(r#"[{"op":"move","file":"Work/Shop.md","to":"Work/Store.md"}]"#), day(), &[]);
        assert_eq!((renamed.changes.len(), renamed.doubts.len()), (0, 1));
        let done = apply(&t.0, &notes, &ops(r#"[{"op":"move","file":"Work/Shop.md","to":"Done/Shop.md"}]"#), day(), &[]);
        assert!(t.0.join("Done/Shop.md").exists() && !t.0.join("Work/Shop.md").exists());
        put_back(&t.0, &done.touched).unwrap();
        assert!(!t.0.join("Done/Shop.md").exists() && t.read("Work/Shop.md").contains("It sells"));
    }

    #[test]
    fn tells_the_answer_from_what_to_file() {
        let (said, plan) = read_answer(
            "It is in `a.ts`.\n\n<notes>{\"known\":[{\"file\":\"a\",\"text\":\"{b}\",\"done\":true}],\"doubts\":[{\"question\":\"Where?\"}],\"end\":true}</notes>\nBye",
        );
        let plan = plan.unwrap().unwrap();
        assert_eq!(said, "It is in `a.ts`.\n\nBye");
        assert!(plan.known[0].done && plan.doubts[0].question == "Where?" && plan.end && plan.changes.is_empty());
        // Only an answer, also when it has code in it.
        let code = "Use this:\n```json\n{\"changes\": 1}\n```";
        assert!(matches!(read_answer(code), (said, None) if said == code));
        // Without its marks, cut short, or empty.
        assert!(matches!(read_answer("```json\n{\"changes\":[]}\n```"), (said, Some(Ok(_))) if said.is_empty()));
        assert!(matches!(read_answer("Ok\n<notes>{\"changes\":[{\"op\":"), (_, Some(Err(_)))));
        assert!(matches!(read_answer("<notes>{}</notes>"), (_, Some(Ok(p))) if p.changes.is_empty() && !p.end));
    }

    #[test]
    fn what_to_file_is_not_shown_while_it_is_written() {
        assert_eq!(readable("It is <b"), ("It is <b", false));
        assert_eq!(readable("It is so.\n<not"), ("It is so.\n", false));
        assert_eq!(readable("It is so.\n\n<notes>{\"ch"), ("It is so.", true));
        assert_eq!(readable("{\"changes\":"), ("", true));
    }

    #[test]
    fn day_of_a_recording() {
        let d = |y, m, d| NaiveDate::from_ymd_opt(y, m, d);
        assert_eq!(day_of(Path::new(r"C:\a\24-11-2026\Record (1).mp3")), d(2026, 11, 24));
        assert_eq!(day_of(Path::new(r"C:\a\REC_20261130_101500.m4a")), d(2026, 11, 30));
        assert_eq!(day_of(Path::new(r"C:\a\2026-12-01 team.wav")), d(2026, 12, 1));
        assert_eq!(day_of(Path::new(r"C:\a\12-25-2026.wav")), d(2026, 12, 25), "month first");
        assert_eq!(day_of(Path::new(r"C:\nowhere\call 5551234567.mp3")), None, "a phone number is not a date");
    }

    #[test]
    fn transcripts_are_readable() {
        let piece = |start: f64, end: f64, text: &str| crate::speech::Piece { start, end, text: text.into() };
        let t = Transcript { seconds: 4000.0, pieces: vec![piece(0.0, 20.0, "One"), piece(20.0, 38.0, "two."), piece(38.0, 60.0, "Three."), piece(3700.0, 3705.0, "Bye.")] };
        assert_eq!(paragraphs(&t), "**[00:00 - 00:38]** One two.\n\n**[00:38 - 01:00]** Three.\n\n**[1:01:40 - 1:01:45]** Bye.\n");
        assert_eq!(file_name(Path::new("a/Record (site.com) (1).mp3")), "Record site com 1");
        let notes = ["Reuniones/x.md", "Shop/Juntas/y.md"].map(|p| Note { path: p.into(), text: String::new(), at: 0 });
        assert_eq!((meetings_folder(&notes, "").as_str(), meetings_folder(&notes, "Shop").as_str()), ("Reuniones", "Shop/Juntas"));
        assert!(meetings_folder(&notes, "Home").starts_with("Home/"));
    }
}
