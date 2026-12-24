//! The answer the user keeps in view while going through it: they reply to one of its lines, then
//! to another, with other things in between. The agent gets it with a mark on each line that
//! has no number of its own (the others go by theirs, as the user calls them) and says only which ones
//! change, how they read now and where they go; the answer itself is never written again.
//!
//! A line is known by its place in the text as it was written, wherever it goes later: what was
//! said of it, and the number the user knows it by, stay with it.
//!
//! What happens to a line is added to its message and the last thing said of it wins, so undoing
//! a message takes back only its own.
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::notebook::{fold, heads};

/// Lines an answer needs to be kept in view without being asked to.
const LIST: usize = 3;
/// What is sent of it, in bytes.
const SENT_MAX: usize = 16_000;
const LINE_MAX: usize = 1500;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum LineState {
    /// It says something else now.
    Changed,
    Done,
    /// It no longer goes, and it stays there struck out.
    Dropped,
    /// It says the same in another place.
    Moved,
    /// Taken out: it is not shown.
    Removed,
    /// Seen to, and it stays as it was.
    Answered,
}

/// What became of a line of an answer.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, specta::Type)]
pub struct LineMark {
    /// Its place in the text of the message, from 0.
    pub line: u32,
    pub state: LineState,
    /// How it reads now; "" if it reads the same.
    pub text: String,
    /// The message that did it.
    pub by: i64,
    /// Where it goes: under this title or next to this line, by its place in the text.
    #[serde(default)]
    pub to: Option<u32>,
    /// The first under that title or right before that line, and not the last or right after.
    #[serde(default)]
    pub first: bool,
}

/// An answer some of whose lines have gone to another place or out of it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, specta::Type)]
pub struct Arranged {
    pub text: String,
    /// Which line of the answer, as it was written, is each one of `text`.
    pub lines: Vec<u32>,
}

/// A line of an answer.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, specta::Type)]
pub struct ChatLine {
    pub message: i64,
    pub line: u32,
}

/// An item of a list: its indentation and its bullet or number, and its text. The page finds them
/// the same way (lib/markdown.ts).
fn item(line: &str) -> Option<(&str, &str)> {
    let rest = line.trim_start();
    let indent = line.len() - rest.len();
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let mark = match rest.as_bytes().get(digits)? {
        b'-' | b'*' | b'+' if digits == 0 => 1,
        b'.' | b')' if (1..10).contains(&digits) => digits + 1,
        _ => return None,
    };
    let (head, text) = line.split_at(indent + mark);
    let bare: String = rest.split_whitespace().collect();
    let rule = bare.len() > 2 && ["-", "*"].iter().any(|c| bare.replace(c, "").is_empty());
    (text.starts_with(char::is_whitespace) && !text.trim().is_empty() && !rule).then(|| (head, text.trim()))
}

/// Each line of `text`, with whether it is inside a block of code.
fn lines(text: &str) -> impl Iterator<Item = (u32, &str, bool)> {
    let mut code = false;
    text.lines().enumerate().map(move |(i, l)| {
        let fence = ["```", "~~~"].iter().any(|f| l.trim_start().starts_with(f));
        code ^= fence;
        (i as u32, l, code || fence)
    })
}

/// The items of `text`: where each one is and what it says.
fn items(text: &str) -> impl Iterator<Item = (u32, &str)> {
    lines(text).filter(|l| !l.2).filter_map(|(i, l, _)| Some((i, item(l)?.1)))
}

/// It is something to go through one by one.
pub fn is_list(text: &str) -> bool {
    items(text).nth(LIST - 1).is_some()
}

/// How a line reads now.
pub fn line_now(text: &str, marks: &[LineMark], line: u32) -> Option<String> {
    let was = items(text).find(|i| i.0 == line)?.1;
    let now = marks.iter().rev().find(|m| m.line == line && !m.text.is_empty()).map(|m| m.text.as_str());
    Some(now.unwrap_or(was).into())
}

/// What a line the user replies to says now, all in one, with the number its list gives it: it is
/// the one they go by, and without it the answer would number its points again.
pub fn quote(text: &str, marks: &[LineMark], line: u32) -> Option<String> {
    let now = line_now(text, marks, line)?.split_whitespace().collect::<Vec<_>>().join(" ");
    let head = text.lines().nth(line as usize).and_then(item).map_or("", |i| i.0.trim());
    Some(if head.starts_with(|c: char| c.is_ascii_digit()) { format!("{head} {now}") } else { now })
}

/// What became of a line, by the last thing said of it.
fn state(marks: &[LineMark], line: u32) -> Option<LineState> {
    marks.iter().rev().find(|m| m.line == line).map(|m| m.state)
}

/// The mark of a line without a number: AA, AB… It has no digits, not to be taken for a number.
fn mark(line: usize) -> String {
    let letter = |n: usize| char::from(b'A' + (n % 26) as u8);
    let two = format!("{}{}", letter(line / 26), letter(line));
    if line < 26 * 26 {
        two
    } else {
        format!("{}{two}", letter(line / (26 * 26) - 1))
    }
}

/// `line` with its indentation changed by `by` spaces.
fn indented(line: &str, by: isize) -> String {
    let own = line.len() - line.trim_start().len();
    let less = own.min(by.min(0).unsigned_abs());
    format!("{}{}", " ".repeat(by.max(0).unsigned_abs()), &line[less..])
}

/// The lines of an answer in the order they go now.
struct Sheet<'a> {
    text: Vec<&'a str>,
    /// Of each line of the text: the level of a title.
    level: Vec<Option<usize>>,
    /// Of each line of the text: it is an item of a list.
    item: Vec<bool>,
    /// Each line, by its place in the text, and how much its indentation has changed.
    rows: Vec<(usize, isize)>,
}

impl<'a> Sheet<'a> {
    fn new(text: &'a str) -> Self {
        let all: Vec<(u32, &str, bool)> = lines(text).collect();
        let text: Vec<&str> = all.iter().map(|l| l.1).collect();
        let mut level = vec![None; text.len()];
        for h in heads(&text).into_iter().filter(|h| !all[h.line].2) {
            level[h.line] = Some(h.level);
        }
        let item = all.iter().map(|l| !l.2 && item(l.1).is_some()).collect();
        Sheet { rows: (0..text.len()).map(|i| (i, 0)).collect(), text, level, item }
    }

    /// The answer as it was, with its lines where they have been taken.
    fn moved(text: &'a str, marks: &[LineMark]) -> Self {
        let mut s = Sheet::new(text);
        let moves: Vec<&LineMark> = marks.iter().filter(|m| m.to.is_some()).collect();
        for group in moves.chunk_by(|a, b| (a.by, a.to, a.first) == (b.by, b.to, b.first)) {
            let Some(to) = group[0].to.map(|t| t as usize).filter(|&t| t < s.text.len()) else { continue };
            // Several that go to the same place keep their order.
            let mut lines: Vec<usize> = group.iter().map(|m| m.line as usize).collect();
            if s.level[to].is_some() == group[0].first {
                lines.reverse();
            }
            lines.into_iter().for_each(|l| s.go(l, to, group[0].first));
        }
        s
    }

    /// The number of an item.
    fn number(&self, line: usize) -> Option<&str> {
        let head = item(self.text[line]).filter(|_| self.item[line])?.0.trim().trim_end_matches(['.', ')']);
        Some(head).filter(|h| h.starts_with(|c: char| c.is_ascii_digit()))
    }

    /// What the agent calls a line: its number, as the user does, or a mark if it has none or it
    /// is not the only one with it.
    fn name(&self, line: usize) -> String {
        let number = self.number(line).filter(|n| (0..self.text.len()).filter(|&i| self.number(i) == Some(n)).count() == 1);
        number.map_or_else(|| mark(line), str::to_string)
    }

    /// The line the agent speaks of.
    fn line(&self, said: &Value) -> Option<u32> {
        let said = said.as_u64().map(|n| n.to_string()).or_else(|| said.as_str().map(|s| s.trim_matches(['[', ']', ' ', '.', ')']).to_string()))?;
        (0..self.text.len()).filter(|&i| self.item[i] || self.level[i].is_some()).find(|&i| self.name(i) == said).map(|i| i as u32)
    }

    fn at(&self, line: usize) -> Option<usize> {
        self.rows.iter().position(|r| r.0 == line)
    }

    fn blank(&self, at: usize) -> bool {
        self.text[self.rows[at].0].trim().is_empty()
    }

    fn depth(&self, at: usize) -> isize {
        let (line, by) = self.rows[at];
        (self.text[line].len() - self.text[line].trim_start().len()) as isize + by
    }

    /// Where an item ends, with what hangs from it.
    fn end(&self, at: usize) -> usize {
        let more = (at + 1..self.rows.len()).take_while(|&i| self.blank(i) || self.depth(i) > self.depth(at));
        more.filter(|&i| !self.blank(i)).last().map_or(at + 1, |i| i + 1)
    }

    /// Where what is under a title ends: at the next one or, `whole`, at the next one that is not
    /// under it.
    fn section(&self, at: usize, whole: bool) -> usize {
        let own = self.level[self.rows[at].0].filter(|_| whole).unwrap_or(usize::MAX);
        (at + 1..self.rows.len()).find(|&i| self.level[self.rows[i].0].is_some_and(|l| l <= own)).unwrap_or(self.rows.len())
    }

    /// Takes an item, with what hangs from it, under the title or next to the item `to`.
    fn go(&mut self, line: usize, to: usize, first: bool) {
        let Some(from) = self.at(line).filter(|_| self.item[line] && (self.item[to] || self.level[to].is_some())) else { return };
        let end = self.end(from);
        // It cannot go inside itself.
        if self.at(to).is_none_or(|t| (from..end).contains(&t)) {
            return;
        }
        let was = self.depth(from);
        let block: Vec<(usize, isize)> = self.rows.drain(from..end).collect();
        let Some(t) = self.at(to) else { return };
        let (at, depth) = if self.item[to] {
            (if first { t } else { self.end(t) }, self.depth(t))
        } else {
            let until = self.section(t, false);
            let mut items = (t + 1..until).filter(|&i| self.item[self.rows[i].0]);
            match items.next() {
                None => ((t..until).rfind(|&i| !self.blank(i)).unwrap_or(t) + 1, 0),
                Some(i) if first => (i, self.depth(i)),
                Some(i) => {
                    let depth = self.depth(i);
                    (self.end(items.rfind(|&j| self.depth(j) <= depth).unwrap_or(i)), depth)
                }
            }
        };
        self.rows.splice(at..at, block.into_iter().map(|(l, by)| (l, by + depth - was)));
    }
}

/// Something reads or goes differently after them, and not only as seen to.
pub fn changes(marks: &[LineMark]) -> bool {
    marks.iter().any(|m| m.state != LineState::Answered)
}

/// The answer without the lines that were taken out and with the others where they go now, for
/// the page. None if they are all where they were.
pub fn arranged(text: &str, marks: &[LineMark]) -> Option<Arranged> {
    if !marks.iter().any(|m| m.to.is_some() || m.state == LineState::Removed) {
        return None;
    }
    let was = Sheet::new(text);
    let mut s = Sheet::moved(text, marks);
    for line in (0..s.text.len()).filter(|&l| state(marks, l as u32) == Some(LineState::Removed)) {
        if let Some(at) = s.at(line) {
            s.rows.drain(at..s.end(at));
        }
    }
    // A title left with nothing under it goes too.
    for at in (0..s.rows.len()).rev() {
        let line = s.rows[at].0;
        let end = s.section(at, true);
        if s.level[line].is_some() && (at + 1..end).all(|i| s.blank(i)) && (line..was.section(line, true)).any(|l| was.item[l]) {
            s.rows.drain(at..end);
        }
    }
    let text: Vec<String> = s.rows.iter().map(|&(l, by)| indented(s.text[l], by)).collect();
    Some(Arranged { text: text.join("\n"), lines: s.rows.iter().map(|r| r.0 as u32).collect() })
}

/// The answer as it is now, with the mark of each of its lines and titles, for the agent. What
/// was taken out goes too, said so: they may want it back.
pub fn numbered(text: &str, marks: &[LineMark]) -> String {
    let mut out = String::new();
    let s = Sheet::moved(text, marks);
    for &(i, by) in &s.rows {
        let l = s.text[i];
        let one = match item(l).filter(|_| s.item[i]) {
            None if s.level[i].is_some() => {
                let (hashes, title) = l.split_at(l.len() - l.trim_start_matches('#').len());
                format!("{hashes}{}[{}] {}\n", if hashes.is_empty() { "" } else { " " }, mark(i), title.trim())
            }
            None => format!("{}\n", indented(l, by)),
            Some((head, _)) => {
                let mark = if s.name(i) == mark(i) { format!(" [{}]", mark(i)) } else { String::new() };
                let i = i as u32;
                let state = match state(marks, i) {
                    Some(LineState::Done) => " (done)",
                    Some(LineState::Dropped) => " (dropped)",
                    Some(LineState::Removed) => " (removed)",
                    _ => "",
                };
                format!("{}{mark} {}{state}\n", indented(head, by), line_now(text, marks, i).unwrap_or_default())
            }
        };
        if out.len() + one.len() > SENT_MAX {
            break;
        }
        out += &one;
    }
    out
}

/// What the agent says of the lines: `{"n":"4","state":"changed","text":"...","to":"AC","at":"end"}`.
/// One that cannot be understood is left out: it must not take down what there is to file.
pub fn read(said: &[Value], text: &str, marks: &[LineMark], by: i64) -> Vec<LineMark> {
    let mut out: Vec<LineMark> = Vec::new();
    let sheet = Sheet::new(text);
    for v in said {
        let Some((line, was)) = sheet.line(&v["n"]).and_then(|n| Some((n, line_now(text, marks, n)?))) else { continue };
        let to = sheet.line(&v["to"]).filter(|&t| t != line);
        let new = v["text"].as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
        // Without the bullet or number and the mark it was given with, in any order.
        let mark = format!("[{}]", mark(line as usize));
        let new = new.strip_prefix(&mark).unwrap_or(&new).trim();
        let new = item(new).map_or(new, |i| i.1);
        let new = new.strip_prefix(&mark).unwrap_or(new).trim();
        let new = if new.len() > LINE_MAX || fold(new) == fold(&was) { "" } else { new };
        let state = match v["state"].as_str().unwrap_or("") {
            "done" => LineState::Done,
            "dropped" => LineState::Dropped,
            "removed" => LineState::Removed,
            "moved" if to.is_some() => LineState::Moved,
            _ if new.is_empty() && to.is_some() => LineState::Moved,
            _ if new.is_empty() => LineState::Answered,
            _ => LineState::Changed,
        };
        // Struck out, it is read as it was.
        let mut one = LineMark {
            line,
            state,
            text: if matches!(state, LineState::Changed | LineState::Moved) { new.to_string() } else { String::new() },
            by,
            to: to.filter(|_| state != LineState::Removed),
            first: v["at"].as_str() == Some("start"),
        };
        // Said twice, once for what it says and again for where it goes.
        if let Some(i) = out.iter().position(|m| m.line == line) {
            let before = out.remove(i);
            if one.to.is_none() && state != LineState::Removed {
                (one.to, one.first) = (before.to, before.first);
            }
            if one.text.is_empty() && state == LineState::Moved {
                one.text = before.text;
            }
        }
        out.push(one);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const TEXT: &str = "To do:\n\n- **Shop:** pay\n  - call Ana\n* * *\n1. ship\n```\n- not this\n```\n-\n-no\n12) last";

    #[test]
    fn its_lines_are_the_items_of_its_lists() {
        assert_eq!(items(TEXT).collect::<Vec<_>>(), [(2, "**Shop:** pay"), (3, "call Ana"), (5, "ship"), (11, "last")]);
        assert!(is_list(TEXT) && !is_list("- a\n- b\n\n**c**") && !is_list("") && !is_list("```\n- a\n- b\n- c\n```"));
    }

    #[test]
    fn the_agent_gets_it_as_it_is_now() {
        let mark = |line, state, text: &str| LineMark { line, state, text: text.into(), by: 1, to: None, first: false };
        let marks = [mark(2, LineState::Changed, "**Shop:** pay on Friday"), mark(2, LineState::Answered, ""), mark(3, LineState::Done, "")];
        let s = numbered(TEXT, &marks);
        for part in ["To do:\n", "\n- [AC] **Shop:** pay on Friday\n", "\n  - [AD] call Ana (done)\n", "\n1. ship\n", "\n- not this\n"] {
            assert!(s.contains(part), "{part}: {s}");
        }
        assert_eq!((line_now(TEXT, &marks, 5).as_deref(), line_now(TEXT, &marks, 0), line_now(TEXT, &marks, 99)), (Some("ship"), None, None));
        let quotes = [2, 5, 11, 0].map(|l| quote(TEXT, &marks, l));
        assert_eq!(quotes.each_ref().map(|q| q.as_deref()), [Some("**Shop:** pay on Friday"), Some("1. ship"), Some("12) last"), None]);
        assert!(numbered(&"- á line of a list\n".repeat(9000), &[]).len() <= SENT_MAX);
    }

    const WEEK: &str = "Hi.\n\n## This week\n\n**Today**\n1. pay\n\n**Tomorrow**\n\n2. ship\n   - by train\n\n   and early\n3. call\n\n## No date\n\n**Shop**\n\n4. paint\n5. clean\n\n**House**\n\n- roof\n\nThat is all.";

    /// What `WEEK` says after `said`, a message each, without its blank lines.
    fn week(said: &[Value]) -> (String, Vec<LineMark>) {
        let mut marks = Vec::new();
        for (i, s) in said.iter().enumerate() {
            let new = read(s.as_array().unwrap(), WEEK, &marks, i as i64);
            marks.extend(new);
        }
        let now = arranged(WEEK, &marks).map_or(WEEK.to_string(), |a| {
            assert_eq!(a.text.lines().count(), a.lines.len());
            a.text
        });
        (now.lines().filter(|l| !l.is_empty()).collect::<Vec<_>>().join("|"), marks)
    }

    #[test]
    fn a_line_goes_by_the_number_the_user_sees() {
        assert_eq!([0, 25, 26, 675, 676, 1352].map(mark), ["AA", "AZ", "BA", "ZZ", "AAA", "BAA"]);
        let s = Sheet::new(WEEK);
        let line = |v: Value| s.line(&v);
        assert_eq!([json!(5), json!("5"), json!("5."), json!("AE"), json!("[AK]")].map(line), [Some(20), Some(20), Some(20), Some(4), Some(10)]);
        // One that is not there, or a line that is not in a list.
        assert_eq!([json!(9), json!("L5"), json!("AA"), json!(null), json!("")].map(line), [None; 5]);
        // The same number twice: each has its mark.
        let twice = "1. a\n\ntext\n\n1. b\n2. c";
        assert_eq!(numbered(twice, &[]), "1. [AA] a\n\ntext\n\n1. [AE] b\n2. c\n");
        let s = Sheet::new(twice);
        assert_eq!([json!(1), json!("AE"), json!(2)].map(|v| s.line(&v)), [None, Some(4), Some(5)]);
    }

    #[test]
    fn a_line_goes_to_another_place_with_its_number() {
        let to = |n: usize, to: usize, at: &str| json!({"n": Sheet::new(WEEK).name(n), "state": "moved", "to": Sheet::new(WEEK).name(to), "at": at});
        assert_eq!(arranged(WEEK, &week(&[json!([{"n": 1, "state": "done"}])]).1), None);
        // Under a title, in their order; the title they leave empty goes, and the others stay.
        let (now, marks) = week(&[json!([to(19, 4, "end"), to(20, 4, "end")])]);
        assert_eq!(now, "Hi.|## This week|**Today**|1. pay|4. paint|5. clean|**Tomorrow**|2. ship|   - by train|   and early|3. call|## No date|**House**|- roof|That is all.");
        assert_eq!(arranged(WEEK, &marks).unwrap().lines[4..8], [4, 5, 19, 20]);
        // The agent still has the empty title, to take something back there.
        let s = numbered(WEEK, &marks);
        assert!(s.contains("## [AC] This week\n") && s.contains("[AE] **Today**\n1. pay\n4. paint\n") && s.contains("[AR] **Shop**\n"), "{s}");
        let (now, _) = week(&[json!([to(19, 4, "end")]), json!([to(19, 17, "start")])]);
        assert!(now.ends_with("**Shop**|4. paint|5. clean|**House**|- roof|That is all."), "{now}");
        // First of all, or next to another line, with what hangs from it.
        let (now, _) = week(&[json!([to(19, 4, "start"), to(20, 4, "start"), to(9, 24, "end"), to(13, 24, "end")])]);
        assert_eq!(now, "Hi.|## This week|**Today**|4. paint|5. clean|1. pay|## No date|**House**|- roof|2. ship|   - by train|   and early|3. call|That is all.");
        // Among what hangs from another, or out of it.
        assert!(week(&[json!([to(5, 10, "start")])]).0.contains("2. ship|   1. pay|   - by train|"));
        assert!(week(&[json!([to(10, 4, "end")])]).0.contains("1. pay|- by train|**Tomorrow**|2. ship|   and early|3. call"));
        // Neither inside itself nor where there is nothing.
        for bad in [to(9, 10, "end"), to(9, 9, "end"), to(9, 0, "end"), json!({"n": 2, "state": "moved", "to": "ZZ"})] {
            let (now, _) = week(&[json!([bad])]);
            assert!(now.contains("**Tomorrow**|2. ship|   - by train|   and early|3. call"), "{now}");
        }
    }

    #[test]
    fn a_line_is_taken_out_and_can_come_back() {
        let (now, marks) = week(&[json!([{"n": 2, "state": "removed"}, {"n": "4", "state": "removed"}, {"n": "5.", "state": "removed"}, {"n": mark(24), "state": "removed"}])]);
        // What hung from it goes too, and so does a title left with nothing.
        assert_eq!(now, "Hi.|## This week|**Today**|1. pay|**Tomorrow**|3. call|## No date|**House**|That is all.");
        assert!(numbered(WEEK, &marks).contains("2. ship (removed)\n"));
        // One with titles under it, once they have all gone.
        let two = "## A\n**B**\n- x\n**C**\n- y\n## D\n- z";
        let gone = read(&[json!({"n": "AC", "state": "removed"}), json!({"n": "AE", "state": "moved", "to": "AF"})], two, &[], 1);
        assert_eq!(arranged(two, &gone).unwrap(), Arranged { text: "## D\n- z\n- y".into(), lines: vec![5, 6, 4] });
        let (now, _) = week(&[json!([{"n": 2, "state": "removed"}]), json!([{"n": "2.", "state": "answered"}])]);
        assert_eq!(now, week(&[]).0);
        // Said twice: what it says and where it goes.
        let (_, marks) = week(&[json!([{"n": 4, "state": "changed", "text": "paint it"}, {"n": 4, "state": "moved", "to": "AE"}, {"n": 1, "to": "AH", "state": "done"}])]);
        assert_eq!((marks[0].text.as_str(), marks[0].to, marks[0].state), ("paint it", Some(4), LineState::Moved));
        assert_eq!((marks[1].to, marks[1].state), (Some(7), LineState::Done));
    }

    #[test]
    fn only_what_makes_sense_changes_a_line() {
        let said = [
            json!({"n": "AC", "state": "changed", "text": "- [AC] **Shop:**  pay\non Friday"}),
            json!({"n": "[AD]", "state": "done", "text": "call Ana"}),
            json!({"n": 1, "state": "changed", "text": "1. Ship"}),
            json!({"n": 12, "state": "answered"}),
            json!({"n": 0, "state": "done"}),
            json!({"n": -1, "state": "done"}),
            json!("2"),
        ];
        let got: Vec<_> = read(&said, TEXT, &[], 7).into_iter().map(|m| (m.line, m.state, m.text, m.by)).collect();
        assert_eq!(
            got,
            [
                (2, LineState::Changed, "**Shop:** pay on Friday".to_string(), 7),
                (3, LineState::Done, String::new(), 7),
                (5, LineState::Answered, String::new(), 7),
                (11, LineState::Answered, String::new(), 7),
            ]
        );
    }
}
