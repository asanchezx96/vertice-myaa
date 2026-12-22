//! The answer the user keeps in view while going through it: they reply to one of its lines, then
//! to another, with other things in between. The agent gets it with a mark on each line (L and its
//! place in the text, not to be taken for the number the user sees) and says only which ones
//! change and how they read now; the answer itself is never written again.
//!
//! What happens to a line is added to its message and the last thing said of it wins, so undoing
//! a message takes back only its own.
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::notebook::fold;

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
    /// It no longer goes.
    Dropped,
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

/// The answer as it is now, with the mark of each of its lines, for the agent.
pub fn numbered(text: &str, marks: &[LineMark]) -> String {
    let mut out = String::new();
    for (i, l, code) in lines(text) {
        let one = match item(l).filter(|_| !code) {
            None => format!("{l}\n"),
            Some((head, _)) => {
                let state = match marks.iter().rev().find(|m| m.line == i).map(|m| m.state) {
                    Some(LineState::Done) => " (done)",
                    Some(LineState::Dropped) => " (dropped)",
                    _ => "",
                };
                format!("{head} [L{i}] {}{state}\n", line_now(text, marks, i).unwrap_or_default())
            }
        };
        if out.len() + one.len() > SENT_MAX {
            break;
        }
        out += &one;
    }
    out
}

/// What the agent says of the lines: `{"n":"L4","state":"changed","text":"..."}`. One that cannot be
/// understood is left out: it must not take down what there is to file.
pub fn read(said: &[Value], text: &str, marks: &[LineMark], by: i64) -> Vec<LineMark> {
    let mut out: Vec<LineMark> = Vec::new();
    for v in said {
        let n = v["n"].as_u64().or_else(|| v["n"].as_str()?.trim_matches(['[', ']', ' ', 'L', 'l']).parse().ok());
        let Some((line, was)) = n.and_then(|n| u32::try_from(n).ok()).and_then(|n| Some((n, line_now(text, marks, n)?))) else { continue };
        let new = v["text"].as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
        // Without the bullet or number and the mark it was given with, in any order.
        let mark = format!("[L{line}]");
        let new = new.strip_prefix(&mark).unwrap_or(&new).trim();
        let new = item(new).map_or(new, |i| i.1);
        let new = new.strip_prefix(&mark).unwrap_or(new).trim();
        let new = if new.len() > LINE_MAX || fold(new) == fold(&was) { "" } else { new };
        let state = match v["state"].as_str().unwrap_or("") {
            "done" => LineState::Done,
            "dropped" => LineState::Dropped,
            _ if new.is_empty() => LineState::Answered,
            _ => LineState::Changed,
        };
        // Struck out, it is read as it was.
        let text = if state == LineState::Changed { new.to_string() } else { String::new() };
        out.retain(|m| m.line != line);
        out.push(LineMark { line, state, text, by });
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
        let mark = |line, state, text: &str| LineMark { line, state, text: text.into(), by: 1 };
        let marks = [mark(2, LineState::Changed, "**Shop:** pay on Friday"), mark(2, LineState::Answered, ""), mark(3, LineState::Done, "")];
        let s = numbered(TEXT, &marks);
        for part in ["To do:\n", "\n- [L2] **Shop:** pay on Friday\n", "\n  - [L3] call Ana (done)\n", "\n1. [L5] ship\n", "\n- not this\n"] {
            assert!(s.contains(part), "{part}: {s}");
        }
        assert_eq!((line_now(TEXT, &marks, 5).as_deref(), line_now(TEXT, &marks, 0), line_now(TEXT, &marks, 99)), (Some("ship"), None, None));
        assert!(numbered(&"- á line of a list\n".repeat(9000), &[]).len() <= SENT_MAX);
    }

    #[test]
    fn only_what_makes_sense_changes_a_line() {
        let said = [
            json!({"n": "L2", "state": "changed", "text": "- [L2] **Shop:**  pay\non Friday"}),
            json!({"n": "[L3]", "state": "done", "text": "call Ana"}),
            json!({"n": 5, "state": "changed", "text": "[L5] 1. Ship"}),
            json!({"n": 11, "state": "answered"}),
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
