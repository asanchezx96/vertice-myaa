//! Where the user keeps their notes: a folder of text files, be it an Obsidian vault, the folder
//! of another app or just one more on the disk. Choosing what an agent needs to see of it, and
//! changing it one line or block at a time.
//!
//! Nothing here depends on how it is organised: its own notes say so, and the agent reads them.
//! See notes.rs for who asks for the changes.
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

use serde_json::Value;

use crate::util::{mtime_ms, read_json, write_atomic};

/// Notes bigger than this are given in part.
const NOTE_MAX: usize = 16_000;
const INDEX_MAX: usize = 14_000;

// ---------------- finding it ----------------

/// The vaults Obsidian knows on this computer, if it is here: the open ones first and then the
/// latest used.
pub fn obsidian_vaults() -> Vec<PathBuf> {
    let file = std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("obsidian").join("obsidian.json"));
    file.and_then(|f| read_json(&f)).map(|v| vaults_in(&v)).unwrap_or_default().into_iter().filter(|p| p.is_dir()).collect()
}

fn vaults_in(v: &Value) -> Vec<PathBuf> {
    let mut list: Vec<(bool, i64, PathBuf)> = v["vaults"]
        .as_object()
        .into_iter()
        .flat_map(|o| o.values())
        .filter_map(|x| Some((x["open"] == true, x["ts"].as_i64().unwrap_or(0), PathBuf::from(x["path"].as_str()?))))
        .collect();
    list.sort_by_key(|a| std::cmp::Reverse((a.0, a.1)));
    list.into_iter().map(|x| x.2).collect()
}

/// The folder belongs to Obsidian: its notes open there.
pub fn is_obsidian(dir: &Path) -> bool {
    dir.join(".obsidian").is_dir()
}

/// Its app understands links like [[this]].
pub fn has_links(dir: &Path) -> bool {
    is_obsidian(dir) || dir.join("logseq").is_dir()
}

/// The files that are notes, by the end of their name.
const KINDS: [&str; 3] = [".md", ".txt", ".markdown"];

fn kind(name: &str) -> Option<&str> {
    KINDS.iter().find_map(|k| name.is_char_boundary(name.len().saturating_sub(k.len())).then(|| &name[name.len().saturating_sub(k.len())..]).filter(|e| e.eq_ignore_ascii_case(k)))
}

/// A name or path without the end that says its kind.
fn bare(path: &str) -> &str {
    kind(path).map_or(path, |k| &path[..path.len() - k.len()])
}

// ---------------- reading it ----------------

pub struct Note {
    /// Path inside the folder, with "/".
    pub path: String,
    pub text: String,
    pub at: i64,
}

impl Note {
    pub fn stem(&self) -> &str {
        stem(&self.path)
    }
}

fn stem(path: &str) -> &str {
    bare(path.rsplit('/').next().unwrap_or(path))
}

/// Every note of the folder; hidden folders (.obsidian, .trash, .git) are not part of it.
pub fn read(root: &Path) -> Vec<Note> {
    fn walk(dir: &Path, prefix: &str, depth: usize, out: &mut Vec<Note>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(kind) = e.file_type() else { continue };
            if name.starts_with('.') || name == "node_modules" || out.len() >= 5000 {
                continue;
            }
            let path = format!("{prefix}{name}");
            if kind.is_dir() && depth < 12 {
                walk(&e.path(), &format!("{path}/"), depth + 1, out);
            } else if kind.is_file() && self::kind(&name).is_some() && e.metadata().is_ok_and(|m| m.len() < 2_000_000) {
                let Ok(bytes) = std::fs::read(e.path()) else { continue };
                let text = String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}').to_string();
                out.push(Note { path, text, at: mtime_ms(&e.path()).unwrap_or(0) });
            }
        }
    }
    let mut out = Vec::new();
    walk(root, "", 0, &mut out);
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// The main folders of the notes: often one for each company, client or side of life.
pub fn main_folders(root: &Path) -> Vec<String> {
    let dirs = std::fs::read_dir(root).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir()));
    let mut out: Vec<String> = dirs.map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| !n.starts_with('.') && n != "node_modules").collect();
    out.sort_by_key(|n| fold(n));
    out
}

/// Lowercase and without accents, to compare what people write by hand.
pub fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// The start of each word that says something: enough to match plurals and verb forms.
fn words(s: &str) -> HashSet<String> {
    fold(s).split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 3).map(|w| w.chars().take(6).collect()).collect()
}

/// Notes that say how everything is organised or hold the tasks: always worth sending.
fn is_guide(n: &Note) -> bool {
    let name = fold(n.stem());
    ["tarea", "pendiente", "task", "todo", "to-do", "indice", "index", "regla", "rules", "moc", "inbox", "bandeja"]
        .iter()
        .any(|k| name.split(|c: char| !(c.is_alphanumeric() || c == '-')).any(|w| w.starts_with(k)))
}

pub fn clip(s: &str, max: usize) -> &str {
    match s.char_indices().map(|(i, _)| i).take_while(|&i| i <= max).last() {
        Some(i) if s.len() > max => &s[..i],
        _ => s,
    }
}

/// Leaves out the values of passwords and keys: the agent does not need them. They are told by
/// their name (`DB_PASSWORD=…`), by how a command takes them (`mysql -p…`, `ssh://ana:…@host`) or
/// by how they begin (`ghp_…`).
pub fn hide_secrets(s: &str) -> String {
    static RE: OnceLock<Vec<(regex_lite::Regex, &str)>> = OnceLock::new();
    let all = RE.get_or_init(|| {
        let value = r#"(?:"[^"\n]{4,}"|'[^'\n]{4,}'|[^\s,;]{4,})"#;
        let name = r"(?:\w*(?:password|passwd|pwd|secret)|(?:\w*[_-])?(?:contrase(?:ñ|n)a|clave|token|api[ _-]?key|access[ _-]?key))[^\s:=]{0,20}|\w*pw|(?:\w*[_-])?pass";
        [
            (format!(r"(?i)\b((?:{name})[ \t]*[:=][ \t]*){value}"), "${1}[…]"),
            (format!(r"(?i)(\s--?(?:password|passwd|pass|token|secret|api-?key)[ \t]+){value}"), "${1}[…]"),
            (format!(r"\b((?:mysql|mariadb)\w*(?:\.exe)?\s(?:[^\n;|&]*?\s)?-p){value}"), "${1}[…]"),
            (format!(r"\b(sshpass\s+-p[ \t]*){value}"), "${1}[…]"),
            (r#"(\s(?:-u|--user)[ \t]*["']?[^\s:"']+:)[^\s"']{4,}"#.into(), "${1}[…]"),
            (r#"(://[^\s/:@"']*:)[^\s/@"']+@"#.into(), "${1}[…]@"),
            (r"(?i)\b((?:bearer|authorization[ \t]*:[ \t]*basic)[ \t]+)[\w.~+/=-]{16,}".into(), "${1}[…]"),
            (r"\b(sk-|gh[opsu]_|github_pat_|glpat-|xox[abp]-|AKIA|AIza)[\w-]{12,}".into(), "${1}[…]"),
        ]
        .into_iter()
        .map(|(re, to)| (regex_lite::Regex::new(&re).expect("valid regex"), to))
        .collect()
    });
    all.iter().fold(s.to_string(), |s, (re, to)| re.replace_all(&s, *to).into_owned())
}

/// What an agent needs of the notes to file `about`: where everything is, and the text of the
/// notes that guide it and of those that speak of the same, up to `max` bytes. `skip`: folder
/// of what Vértice itself wrote about each session.
pub fn digest(notes: &[Note], about: &str, max: usize, skip: &str) -> String {
    let notes: Vec<&Note> = notes.iter().filter(|n| skip.is_empty() || !n.path.starts_with(&format!("{skip}/"))).collect();
    let mut index = String::new();
    for n in &notes {
        let heads: Vec<&str> = n.text.lines().filter(|l| l.starts_with("## ")).map(|l| l[3..].trim()).take(12).collect();
        index += &if heads.is_empty() { format!("{}\n", n.path) } else { format!("{} — {}\n", n.path, clip(&heads.join(" · "), 240)) };
    }
    let mut out = format!("<notes_index>\n{}</notes_index>\n", clip(&index, INDEX_MAX));

    // A word in few notes says more than one in all of them.
    let asked = words(about);
    let sets: Vec<(HashSet<String>, HashSet<String>)> = notes.iter().map(|n| (words(&n.path), words(&n.text))).collect();
    let mut seen: HashMap<&str, f64> = HashMap::new();
    for w in &asked {
        let n = sets.iter().filter(|(p, t)| p.contains(w) || t.contains(w)).count();
        seen.insert(w, if n == 0 { 0.0 } else { (1.0 + notes.len() as f64 / n as f64).ln() });
    }
    let newest = notes.iter().map(|n| n.at).max().unwrap_or(0);
    let mut order: Vec<(f64, usize)> = notes
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let hits: f64 = asked.iter().map(|w| seen[w.as_str()] * (f64::from(u8::from(sets[i].1.contains(w))) + 3.0 * f64::from(u8::from(sets[i].0.contains(w))))).sum();
            // A transcript speaks of everything and files nothing.
            let weight = if fold(&n.path).contains("transcri") { 0.15 } else { 1.0 };
            let days = (newest - n.at) as f64 / 86_400_000.0;
            let score = if is_guide(n) { 1e6 } else { hits * weight + 0.5 / (1.0 + days / 30.0) };
            (score, i)
        })
        .collect();
    order.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut chosen: Vec<usize> = Vec::new();
    let mut size = out.len();
    for (_, i) in order {
        let len = notes[i].text.len().min(NOTE_MAX) + notes[i].path.len() + 30;
        if size + len <= max && !notes[i].text.trim().is_empty() {
            size += len;
            chosen.push(i);
        }
    }
    chosen.sort_unstable();
    for i in chosen {
        let n = notes[i];
        let text = clip(&n.text, NOTE_MAX);
        let more = if text.len() < n.text.len() { "\n[…]" } else { "" };
        out += &format!("<note path=\"{}\">\n{}{more}\n</note>\n", n.path, hide_secrets(text).trim());
    }
    out
}

/// Names of the notes and folders, for what listens to a recording to know how they are written.
pub fn names(notes: &[Note], max: usize) -> String {
    let mut seen = HashSet::new();
    let mut out: Vec<String> = Vec::new();
    let mut size = 0;
    for part in notes.iter().flat_map(|n| bare(&n.path).split('/').rev()) {
        for name in part.split([' ', '-', '(', ')', '_', ',']).filter(|w| w.chars().count() > 2 && w.chars().next().is_some_and(char::is_uppercase)) {
            if size + name.len() < max && seen.insert(fold(name)) {
                size += name.len() + 2;
                out.push(name.to_string());
            }
        }
    }
    out.join(", ")
}

// ---------------- where a change may go ----------------

/// The file of `rel`, a note inside `root`, as an agent wrote it. `None` if it is anything else.
pub fn place(root: &Path, rel: &str) -> Option<(PathBuf, String)> {
    let mut parts: Vec<String> = Vec::new();
    for p in rel.trim().trim_start_matches("./").split(['/', '\\']) {
        let p = p.trim();
        let name = p.split('.').next().unwrap_or("").to_uppercase();
        let device = ["CON", "PRN", "AUX", "NUL"].contains(&name.as_str())
            || (name.len() == 4 && (name.starts_with("COM") || name.starts_with("LPT")) && name.ends_with(|c: char| c.is_ascii_digit()));
        if p.is_empty() || p.starts_with('.') || p.ends_with('.') || device || p.len() > 150 || p.chars().any(|c| c.is_control() || "<>:\"|?*".contains(c)) {
            return None;
        }
        parts.push(p.to_string());
    }
    let last = parts.last_mut()?;
    if kind(last).is_none() {
        last.push_str(".md");
    }
    let rel = parts.join("/");
    let file = root.join(parts.iter().collect::<PathBuf>());
    if parts.len() > 12 || Path::new(&rel).components().any(|c| !matches!(c, Component::Normal(_))) {
        return None;
    }
    // A link inside the folder must not lead out of it.
    let root = root.canonicalize().ok()?;
    let real = file.ancestors().find(|a| a.exists())?.canonicalize().ok()?;
    real.starts_with(&root).then_some((file, rel))
}

/// The note `rel` means: that path or, if it does not exist, the only note with that name.
pub fn find<'a>(notes: &'a [Note], rel: &str) -> Option<&'a Note> {
    let path = rel.trim().trim_start_matches("./").replace('\\', "/");
    let want = fold(bare(&path));
    let same = |n: &&Note| fold(bare(&n.path)) == want;
    notes.iter().find(same).or_else(|| {
        let name = want.rsplit('/').next().unwrap_or(&want).to_string();
        let mut hits = notes.iter().filter(|n| fold(n.stem()) == name);
        hits.next().filter(|_| hits.next().is_none())
    })
}

/// Notes that link to the one called `name` ("[[name]]", "[[name|…]]", "[[name#…]]").
pub fn linked(notes: &[Note], name: &str) -> bool {
    let want = fold(name);
    notes
        .iter()
        .any(|n| fold(&n.text).match_indices("[[").any(|(i, _)| fold(&n.text)[i + 2..].split([']', '|', '#']).next().is_some_and(|l| l.rsplit('/').next() == Some(want.as_str()))))
}

/// A file as it is written: its mark at the start and its line ends are kept.
pub struct Text {
    bom: bool,
    crlf: bool,
    pub text: String,
}

impl Text {
    pub fn new(text: &str) -> Text {
        Text { bom: false, crlf: false, text: text.into() }
    }
    pub fn load(file: &Path) -> std::io::Result<Text> {
        let s = String::from_utf8(std::fs::read(file)?).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        Ok(Text { bom: s.starts_with('\u{feff}'), crlf: s.contains("\r\n"), text: s.trim_start_matches('\u{feff}').replace("\r\n", "\n") })
    }
    pub fn bytes(&self) -> Vec<u8> {
        let body = if self.crlf { self.text.replace('\n', "\r\n") } else { self.text.clone() };
        format!("{}{body}", if self.bom { "\u{feff}" } else { "" }).into_bytes()
    }
    pub fn save(&self, file: &Path) -> std::io::Result<()> {
        write_atomic(file, &self.bytes())
    }
}

// ---------------- changing a note ----------------

/// A heading, or a line all in bold that works as one: its line, its level and its name.
pub struct Head {
    pub line: usize,
    pub level: usize,
    name: String,
}

fn plain(s: &str) -> String {
    fold(s).chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn heads(lines: &[&str]) -> Vec<Head> {
    let mut out = Vec::new();
    let mut code = false;
    for (line, l) in lines.iter().enumerate() {
        if l.trim_start().starts_with("```") {
            code = !code;
        }
        if code {
            continue;
        }
        let hashes = l.chars().take_while(|&c| c == '#').count();
        if (1..=6).contains(&hashes) && l[hashes..].starts_with(' ') {
            out.push(Head { line, level: hashes, name: plain(&l[hashes..]) });
        } else if let Some((bold, rest)) = l.trim_end().strip_prefix("**").and_then(|r| r.split_once("**")) {
            let rest = rest.trim();
            if !bold.is_empty() && (rest.is_empty() || rest == ":" || (rest.starts_with('(') && rest.ends_with(')'))) {
                out.push(Head { line, level: 7, name: plain(bold) });
            }
        }
    }
    out
}

/// Lines of the text directly under a section: up to the next heading of any level.
type Range = std::ops::Range<usize>;

/// `path` is "A > B > C", from the outer heading to the inner one. "" is the text before the
/// first section.
fn section(lines: &[&str], path: &str) -> Option<Range> {
    let hs = heads(lines);
    let until = |i: usize| hs.get(i + 1).map_or(lines.len(), |h| h.line);
    let parts: Vec<String> = path.split(" > ").map(plain).filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        // Under the title of the note, if it starts with one.
        let first = hs.iter().position(|h| h.level < 7);
        return Some(match first {
            Some(i) if hs[i].level == 1 && lines[..hs[i].line].iter().all(|l| l.trim().is_empty()) => hs[i].line + 1..until(i),
            Some(i) => 0..hs[i].line,
            None => 0..lines.len(),
        });
    }
    let inner = |from: usize| hs[from + 1..].iter().position(|h| h.level <= hs[from].level).map_or(hs.len(), |n| from + 1 + n);
    fn walk(hs: &[Head], parts: &[String], range: Range, inner: &dyn Fn(usize) -> usize) -> Vec<usize> {
        let mut out = Vec::new();
        for i in range.filter(|&i| hs[i].name == parts[0]) {
            if parts.len() == 1 {
                out.push(i);
            } else {
                out.extend(walk(hs, &parts[1..], i + 1..inner(i), inner));
            }
        }
        out
    }
    let hit = walk(&hs, &parts, 0..hs.len(), &inner).first().copied().or_else(|| {
        // Only the last name, if there is one like it.
        let same: Vec<usize> = (0..hs.len()).filter(|&i| Some(&hs[i].name) == parts.last()).collect();
        (same.len() == 1).then(|| same[0])
    })?;
    Some(hs[hit].line + 1..until(hit))
}

fn is_item(l: &str) -> bool {
    let t = l.trim_start();
    ["- ", "* ", "+ "].iter().any(|m| t.starts_with(m)) || t.split_once(". ").is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// Names that tell one area of the notes from another: its folder, what its notes begin with
/// ("Shop - Prices") and the ones with more than one word. A single word may be anywhere.
pub fn own_names(notes: &[Note], area: &str) -> Vec<String> {
    let mut out = vec![area.to_string()];
    for n in notes.iter().filter(|n| n.path.split_once('/').is_some_and(|(top, _)| top == area)) {
        out.extend(n.stem().split_once(" - ").map(|(first, _)| first.trim().to_string()));
        out.extend(Some(n.stem().to_string()).filter(|s| plain(s).contains(' ')));
    }
    out.sort();
    out.dedup();
    out
}

/// What an item says it is about: "- [ ] **Shop:** pay" or "- Shop: pay".
fn label(item: &str) -> Option<&str> {
    let t = item.trim_start();
    let t = t.split_once(' ')?.1.trim_start();
    let t = ["[ ] ", "[x] ", "[X] "].iter().find_map(|b| t.strip_prefix(b)).unwrap_or(t).trim_start();
    match t.strip_prefix("**") {
        Some(bold) => bold.split_once("**").map(|b| b.0),
        None => t.split_once(':').map(|c| c.0).filter(|c| c.chars().count() <= 60),
    }
}

/// `text` without the sections and the items that say they are about one of `others`. What
/// names `own` too stays, and so does what says nothing.
pub fn without(text: &str, others: &[String], own: &[String]) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let hs = heads(&lines);
    let word = |s: &str| format!(" {} ", plain(s));
    let list = |names: &[String]| -> Vec<String> { names.iter().map(|n| word(n)).filter(|n| !n.trim().is_empty()).collect() };
    let (own, others) = (list(own), list(others));
    let has = |label: &str, names: &[String]| names.iter().any(|n| label.contains(n.as_str()));
    let theirs = |label: &str| has(&word(label), &others) && !has(&word(label), &own);
    let indent = |l: &str| l.len() - l.trim_start().len();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let head = hs.iter().position(|h| h.line == i);
        if let Some(k) = head.filter(|&k| theirs(&hs[k].name)) {
            i = hs[k + 1..].iter().find(|h| h.level <= hs[k].level).map_or(lines.len(), |h| h.line);
        } else if head.is_none() && is_item(lines[i]) && label(lines[i]).is_some_and(theirs) {
            let at = indent(lines[i]);
            i += 1;
            while i < lines.len() && !lines[i].trim().is_empty() && indent(lines[i]) > at {
                i += 1;
            }
        } else {
            out.push(lines[i]);
            i += 1;
        }
    }
    out.join("\n")
}

/// `block` in the section `path`: at its end or, with `top`, before its first item.
/// `None` when the note has no such section.
pub fn insert(text: &str, path: &str, block: &str, top: bool) -> Option<String> {
    let mut lines: Vec<&str> = text.lines().collect();
    let r = section(&lines, path)?;
    let block: Vec<&str> = block.trim_matches('\n').lines().collect();
    let first_item = r.clone().find(|&i| is_item(lines[i]) && !lines[i].starts_with([' ', '\t']));
    let at = match first_item.filter(|_| top) {
        Some(i) => i,
        None => r.clone().rev().find(|&i| !lines[i].trim().is_empty()).map_or(r.start, |i| i + 1),
    };
    let mut new = block.clone();
    let lists = |a: &str, b: &str| is_item(a) && is_item(b);
    // An item goes right next to the others; anything else, with a blank line between.
    if at > 0 && !lines[at - 1].trim().is_empty() && !lists(lines[at - 1], block.first().unwrap_or(&"")) {
        new.insert(0, "");
    }
    if at < lines.len() && !lines[at].trim().is_empty() && !lists(block.last().unwrap_or(&""), lines[at]) {
        new.push("");
    }
    lines.splice(at..at, new);
    Some(join(&lines))
}

/// `block` under the heading of a day, which is added at the end if it is not there.
pub fn insert_dated(text: &str, title: &str, date: &str, block: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let day = heads(&lines).into_iter().rfind(|h| (2..7).contains(&h.level) && lines[h.line].contains(date)).map(|h| lines[h.line].trim_start_matches('#').trim().to_string());
    if let Some(done) = day.and_then(|d| insert(text, &d, block, false)) {
        return done;
    }
    let body = text.trim_end();
    format!("{body}{}## {title}\n\n{}\n", if body.is_empty() { "" } else { "\n\n" }, block.trim_matches('\n'))
}

/// The lines `old`, as they are in the note but for the spaces around them, become `new` ("" to
/// delete them). `None` unless they are there exactly once.
pub fn replace(text: &str, old: &str, new: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let want: Vec<&str> = old.trim_matches('\n').lines().map(str::trim).collect();
    if want.iter().all(|l| l.is_empty()) || want.len() > 40 {
        return None;
    }
    let mut hits = (0..lines.len().saturating_sub(want.len() - 1)).filter(|&i| want.iter().enumerate().all(|(k, w)| lines[i + k].trim() == *w));
    let at = hits.next().filter(|_| hits.next().is_none())?;
    // An indented line that came without its indentation gets it back.
    let had = &lines[at][..lines[at].len() - lines[at].trim_start().len()];
    let pad = if old.trim_matches('\n').starts_with([' ', '\t']) { "" } else { had };
    let new: Vec<String> = if new.trim().is_empty() { Vec::new() } else { new.trim_matches('\n').lines().map(|l| format!("{pad}{l}")).collect() };
    let mut out: Vec<&str> = lines[..at].to_vec();
    out.extend(new.iter().map(String::as_str));
    out.extend(&lines[at + want.len()..]);
    Some(join(&out))
}

fn join(lines: &[&str]) -> String {
    format!("{}\n", lines.join("\n").trim_end_matches('\n'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn note(path: &str, text: &str) -> Note {
        Note { path: path.into(), text: text.into(), at: 0 }
    }

    const TASKS: &str = "# Tasks\n\nHow they are sorted.\n\n# 1. To do\n\n## First\n\n- [ ] Call Ana\n\t- in the morning\n\n## Systems\n\n**Shop: requests**\n- [ ] Filter\n\n**Garage** (paused)\n- [ ] Doors\n\n# 2. Done\n\n**Shop**\n- [x] Cart\n";

    #[test]
    fn vaults_of_this_computer() {
        let v = json!({ "vaults": { "a": { "path": "C:\\old", "ts": 1 }, "b": { "path": "C:\\new", "ts": 9 }, "c": { "path": "C:\\open", "ts": 5, "open": true } } });
        assert_eq!(vaults_in(&v), [PathBuf::from("C:\\open"), "C:\\new".into(), "C:\\old".into()]);
        assert!(vaults_in(&json!({})).is_empty());
    }

    #[test]
    fn inserts_in_a_section() {
        let t = insert(TASKS, "1. To do > First", "- [ ] Pay", false).unwrap();
        assert!(t.contains("- [ ] Call Ana\n\t- in the morning\n- [ ] Pay\n\n## Systems"), "{t}");
        let t = insert(TASKS, "First", "- [ ] Pay", true).unwrap();
        assert!(t.contains("## First\n\n- [ ] Pay\n- [ ] Call Ana"), "{t}");
        // A line in bold is a section too, with or without what follows it.
        let t = insert(TASKS, "1. To do > Systems > Garage", "- [ ] Paint", false).unwrap();
        assert!(t.contains("- [ ] Doors\n- [ ] Paint\n\n# 2. Done"), "{t}");
        // The same name in two places: the one of the path.
        let t = insert(TASKS, "2. Done > Shop", "- [x] Login", false).unwrap();
        assert!(t.ends_with("- [x] Cart\n- [x] Login\n"), "{t}");
        assert!(insert(TASKS, "Nowhere", "x", false).is_none());
    }

    #[test]
    fn leaves_out_what_is_of_another() {
        let notes = [note("Shop/Shop - Prices.md", ""), note("Home/Garden - Pool.md", ""), note("Home/Ideas.md", ""), note("Home/In/New roof.md", ""), note("a.md", "")];
        assert_eq!(own_names(&notes, "Home"), ["Garden", "Garden - Pool", "Home", "New roof"]);
        let text = "# Tasks\n\n- [ ] **Garden:** water\n\t- at night\n- [ ] **Shop:** pay\n- [ ] Garden: seeds\n- [ ] see the garden\n\n## Ideas\n- a\n\n**Garden**\n- b\n\n**Shop: requests**\n- c\n\n## Home\n### More\n- d\n\n## Shop and Home\n- e";
        let got = without(text, &own_names(&notes, "Home"), &own_names(&notes, "Shop"));
        assert_eq!(got, "# Tasks\n\n- [ ] **Shop:** pay\n- [ ] see the garden\n\n## Ideas\n- a\n\n**Shop: requests**\n- c\n\n## Shop and Home\n- e");
        assert_eq!(without(text, &[], &[]), text);
    }

    #[test]
    fn inserts_without_sections() {
        assert_eq!(insert("- a\n- b", "", "- c", false).unwrap(), "- a\n- b\n- c\n");
        assert_eq!(insert("- a\n- b\n", "", "- c", true).unwrap(), "- c\n- a\n- b\n");
        assert_eq!(insert("", "", "- c", true).unwrap(), "- c\n");
        assert_eq!(insert("some text", "", "- c", true).unwrap(), "some text\n\n- c\n");
        let t = insert(TASKS, "", "Hello", false).unwrap();
        assert!(t.starts_with("# Tasks\n\nHow they are sorted.\n\nHello\n\n# 1. To do"), "{t}");
    }

    #[test]
    fn notes_of_a_day_go_together() {
        let one = insert_dated("# Shop\n\nText\n", "Notes of 22-12-2026", "22-12-2026", "- a");
        assert_eq!(one, "# Shop\n\nText\n\n## Notes of 22-12-2026\n\n- a\n");
        let two = insert_dated(&one, "Notes of 22-12-2026", "22-12-2026", "- b");
        assert_eq!(two, "# Shop\n\nText\n\n## Notes of 22-12-2026\n\n- a\n- b\n");
        assert!(insert_dated(&two, "Notes of 23-12-2026", "23-12-2026", "- c").ends_with("- b\n\n## Notes of 23-12-2026\n\n- c\n"));
        // The day in the title of the note is not a section for it.
        assert_eq!(insert_dated("# Report 22-12-2026\n", "Notes of 22-12-2026", "22-12-2026", "- a").matches("22-12-2026").count(), 2);
    }

    #[test]
    fn replaces_only_what_is_there_once() {
        let t = replace(TASKS, "- [ ] Call Ana", "- [x] Call Ana").unwrap();
        assert!(t.contains("- [x] Call Ana\n\t- in the morning"));
        assert!(replace(TASKS, "- in the morning", "- at noon").unwrap().contains("\n\t- at noon\n"));
        assert!(!replace(TASKS, "- [ ] Filter", "").unwrap().contains("Filter"));
        assert!(replace("a\nb\na\n", "a", "c").is_none(), "twice");
        assert!(replace(TASKS, "- [ ] Nothing", "x").is_none() && replace(TASKS, "", "x").is_none());
    }

    #[test]
    fn code_is_not_a_heading() {
        assert!(insert("```\n# not a title\n```\n", "not a title", "x", false).is_none());
    }

    #[test]
    fn stays_inside_the_folder() {
        let dir = std::env::temp_dir().join(format!("vertice-notebook-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Shop")).unwrap();
        assert_eq!(place(&dir, "Shop/Ideas").unwrap().1, "Shop/Ideas.md");
        assert_eq!(place(&dir, r"New folder\sub\a.md").unwrap().1, "New folder/sub/a.md");
        assert_eq!(place(&dir, "Shop/list.TXT").unwrap().1, "Shop/list.TXT");
        assert_eq!(place(&dir, "Shop/run.exe").unwrap().1, "Shop/run.exe.md", "always a note");
        for bad in ["", "../a.md", "Shop/../../a.md", "C:/a.md", "/a.md", ".obsidian/app.md", "Shop/.hidden.md", "a?.md", "nul.md", "Shop//a.md", "a:b.md", r"\\srv\x\a.md"] {
            assert!(place(&dir, bad).is_none(), "{bad}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn keeps_how_a_file_is_written() {
        let f = std::env::temp_dir().join(format!("vertice-note-{}.md", std::process::id()));
        std::fs::write(&f, "\u{feff}a\r\nb\r\n").unwrap();
        let mut t = Text::load(&f).unwrap();
        assert_eq!(t.text, "a\nb\n");
        t.text.push_str("c\n");
        t.save(&f).unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), "\u{feff}a\r\nb\r\nc\r\n".as_bytes());
        std::fs::remove_file(&f).unwrap();
    }

    #[test]
    fn finds_notes_by_path_or_name() {
        assert_eq!((stem("a/b.markdown"), stem("Año.txt"), stem("v1.2")), ("b", "Año", "v1.2"));
        let ns = [note("Work/Shop.md", "See [[Ana|her]] and [[Home/Garage#Doors]]"), note("Home/Garage.md", ""), note("Work/Ana.md", ""), note("Home/Ana.md", "")];
        assert_eq!(find(&ns, "work/shop").unwrap().path, "Work/Shop.md");
        assert_eq!(find(&ns, "Elsewhere/Garage.md").unwrap().path, "Home/Garage.md");
        assert!(find(&ns, "Ana").is_none(), "two of them");
        assert!(linked(&ns, "Ana") && linked(&ns, "Garage") && !linked(&ns, "Shop"));
    }

    #[test]
    fn chooses_what_to_send() {
        let long = "word ".repeat(2000);
        let ns = [
            note("Log/today.md", "elevator"),
            note("Pendientes.md", "- call"),
            note("Work/Lift.md", "The elevator needs doors\npassword: hunter22"),
            note("Work/Other.md", &long),
            note("Work/transcript.md", &long),
        ];
        let d = digest(&ns, "the elevators make noise", 4000, "Log");
        assert!(d.contains("<note path=\"Pendientes.md\">") && d.contains("<note path=\"Work/Lift.md\">"), "{d}");
        assert!(!d.contains("Log/today") && !d.contains("<note path=\"Work/Other.md\">") && d.contains("Work/Other.md\n"));
        assert!(!d.contains("hunter22"));
        assert_eq!(names(&ns, 100), "Log, Pendientes, Lift, Work, Other");
    }

    #[test]
    fn secrets_are_left_out() {
        for (s, hidden) in [("API_KEY=abc12345", "abc12345"), ("contraseña: Perro123", "Perro123"), ("Access-key = AKIA99", "AKIA99")] {
            assert!(!hide_secrets(s).contains(hidden), "{s}");
        }
        // As they are written in commands.
        for s in [
            "docker exec -e MYSQL_PWD=example1 db mysql -uroot",
            "docker run -e POSTGRES_PASSWORD=example1 postgres",
            "PGPASSWORD='example1 example1' psql -U ana",
            "$env:SSHPW='example1'; python run.py",
            r#"SSH_PW="example1" ./up.sh"#,
            "DB_PASS=example1 npm start",
            "mysql -uroot -pexample1 shop",
            "mysqldump --password example1 shop",
            "sshpass -p example1 ssh ana@host",
            "psql postgres://ana:example1@localhost/shop",
            "redis-cli -u redis://:example1@localhost",
            "curl -u ana:example1 http://localhost",
            "curl -H 'Authorization: Bearer example1example1example1'",
            "gh auth login ghp_example1example1example1",
        ] {
            assert!(!hide_secrets(s).contains("example1"), "{}", hide_secrets(s));
        }
        for s in [
            "the token expires: check it",
            "docker run -p 3307:3306 --name mysql-local mysql:8.0",
            "docker compose -p shop up -d",
            "mkdir -p build && curl http://localhost:3000/a",
            "the basic plan has a pass for the day",
        ] {
            assert_eq!(hide_secrets(s), s);
        }
    }
}
