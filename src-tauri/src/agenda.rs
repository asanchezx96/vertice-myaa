//! The agenda: what has to happen at a given time. A reminder rings (a Windows notice and a card
//! in the chat, until the user says it is done), and a planned task is asked to the agent by
//! itself (chat.rs), as are the summary of the morning and the one of the week.
//!
//! The user asks for them in the chat, in their own words; the agent answers with what to add,
//! change or remove (`read`), and here it is checked and kept, in agenda.json. Times are the ones
//! of the clock of this computer, without time zone: "every day at 9" stays at 9 when it changes.
//!
//! What was due while the computer was off goes off once, when Vértice starts.
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::chat::{ChatArea, ChatBy};
use crate::engine::lock;
use crate::filing::{shown, weekday};
use crate::i18n::{es, tr};
use crate::util::{now_ms, write_atomic, Result};

/// How the time of an item is written.
const AT: &str = "%Y-%m-%dT%H:%M";
const MAX_ITEMS: usize = 200;
const TEXT_MAX: usize = 2000;
/// The summary of the morning is of no use this long after its time.
const MORNING_FOR: i64 = 6;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum AgendaKind {
    /// Tells the user something.
    Remind,
    /// The agent does or looks at something by itself.
    Do,
    /// What there is for today.
    Morning,
    /// What the user did in the week.
    Report,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum AgendaEvery {
    #[default]
    Once,
    Day,
    /// On `days`.
    Week,
    Month,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, specta::Type)]
pub struct AgendaItem {
    pub id: i64,
    pub kind: AgendaKind,
    pub text: String,
    /// The next time, "2026-12-24T15:00".
    pub at: String,
    pub every: AgendaEvery,
    /// Of a weekly one: 1 is Monday and 7 Sunday.
    pub days: Vec<u8>,
    /// Of a monthly one, the day of the month: the 31st is the 30th in April, not from then on.
    pub day: u8,
    /// What it is about, for a planned task; none, everything.
    pub area: Option<ChatArea>,
}

/// A reminder that has rung and that the user has not seen to yet.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, specta::Type)]
pub struct AgendaDue {
    pub id: i64,
    pub text: String,
    /// When it was for.
    pub at: String,
    /// The one of the agenda it comes from, if it repeats.
    pub item: i64,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum AgendaDid {
    Added,
    Changed,
    Removed,
}

/// What an answer did in the agenda.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, specta::Type)]
pub struct AgendaChange {
    pub did: AgendaDid,
    pub item: AgendaItem,
}

/// An item as it was before an answer changed it; none if it was not there.
pub type Before = (i64, Option<AgendaItem>);

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
struct Saved {
    items: Vec<AgendaItem>,
    due: Vec<AgendaDue>,
    /// Who answers what is planned: the last one the user chose.
    by: Option<ChatBy>,
    /// How the user groups their projects, by company or as they like. The pages keep it; here
    /// it is for what is told by group when no page is open.
    groups: Vec<ChatArea>,
    last_id: i64,
}

pub struct Agenda {
    file: PathBuf,
    saved: Mutex<Saved>,
}

/// What goes off now.
#[derive(Debug, PartialEq)]
pub enum Fired {
    Ring(AgendaDue),
    Run(AgendaItem),
}

// ---------------- times ----------------

pub fn parse_at(s: &str) -> Option<NaiveDateTime> {
    let s = s.trim().replace(' ', "T");
    let s = s.get(..16).unwrap_or(&s);
    NaiveDateTime::parse_from_str(s, AT).ok().filter(|d| (2000..2100).contains(&d.year()))
}

fn at(t: NaiveDateTime) -> String {
    t.format(AT).to_string()
}

pub fn now() -> NaiveDateTime {
    chrono::Local::now().naive_local()
}

/// The hour the agent counts from, to the nearest minute: at 10:07:50, "in a minute" is 10:09 and
/// not ten seconds later.
pub fn clock(now: NaiveDateTime) -> String {
    let near = now + chrono::Duration::seconds(30);
    // The day it goes with is still this one.
    (if near.date() == now.date() { near } else { now }).format("%H:%M").to_string()
}

/// `day` of a month or, if it does not have it, its last one.
fn month_day(year: i32, month: u32, day: u32) -> Option<NaiveDate> {
    (0..4).find_map(|less| NaiveDate::from_ymd_opt(year, month, day.checked_sub(less)?))
}

/// The first time after `after` at which a repeating item goes off; none for the ones of once.
fn next(i: &AgendaItem, after: NaiveDateTime) -> Option<NaiveDateTime> {
    let time = parse_at(&i.at)?.time();
    let fits = |d: NaiveDate| match i.every {
        AgendaEvery::Once => false,
        AgendaEvery::Day => true,
        AgendaEvery::Week => i.days.contains(&(d.weekday().number_from_monday() as u8)),
        AgendaEvery::Month => month_day(d.year(), d.month(), u32::from(i.day)) == Some(d),
    };
    (0..63).map(|n| after.date() + Duration::days(n)).filter(|d| fits(*d)).map(|d| d.and_time(time)).find(|t| *t > after)
}

/// Leaves the days as they are kept: in order, each once, and the one of the first time if a
/// weekly item says none.
fn tidy(i: &mut AgendaItem, first: NaiveDateTime) {
    i.days.retain(|d| (1..=7).contains(d));
    i.days.sort_unstable();
    i.days.dedup();
    match i.every {
        AgendaEvery::Week if i.days.is_empty() => i.days = vec![first.weekday().number_from_monday() as u8],
        AgendaEvery::Week => {}
        _ => i.days.clear(),
    }
    i.day = if i.every == AgendaEvery::Month { first.day() as u8 } else { 0 };
}

/// "today at 15:00", "tomorrow, Thursday 2026-12-24, at 15:00"...
pub fn when(t: NaiveDateTime, now: NaiveDateTime) -> String {
    let hour = t.format("%H:%M");
    let (day, days) = (format!("{} {}", weekday(t.date()), shown(t.date())), (t.date() - now.date()).num_days());
    match (days, es()) {
        (0, true) => format!("hoy a las {hour}"),
        (0, false) => format!("today at {hour}"),
        (-1, true) => format!("ayer a las {hour}"),
        (-1, false) => format!("yesterday at {hour}"),
        (1, true) => format!("mañana, {day}, a las {hour}"),
        (1, false) => format!("tomorrow, {day}, at {hour}"),
        (_, true) => format!("{day} a las {hour}"),
        (_, false) => format!("{day} at {hour}"),
    }
}

fn often(i: &AgendaItem) -> String {
    match i.every {
        AgendaEvery::Once => "once".into(),
        AgendaEvery::Day => "every day".into(),
        AgendaEvery::Week => {
            let names = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
            format!("every {}", i.days.iter().filter_map(|d| names.get(usize::from(*d) - 1).copied()).collect::<Vec<_>>().join(", "))
        }
        AgendaEvery::Month => format!("every month, on day {}", i.day),
    }
}

/// The agenda as the agent gets it: the planned ones have numbers, by which it changes them.
pub fn told(items: &[AgendaItem], due: &[AgendaDue]) -> String {
    let mut s = String::new();
    for (n, i) in items.iter().enumerate() {
        let what = match i.kind {
            AgendaKind::Remind => format!("remind: {}", i.text),
            AgendaKind::Do => format!("do: {}", i.text),
            AgendaKind::Morning => "morning: the summary of the day".into(),
            AgendaKind::Report => "report: what the user did in the week".into(),
        };
        let day = parse_at(&i.at).map(|t| weekday(t.date())).unwrap_or_default();
        s += &format!("{}. {day} {} ({}) {what}\n", n + 1, i.at, often(i));
    }
    for d in due {
        s += &format!("- It rang at {} and is still to be done: {}\n", d.at, d.text);
    }
    s
}

// ---------------- what the agent answers ----------------

#[derive(Debug, PartialEq)]
pub enum Op {
    Add(AgendaItem),
    Change(i64, AgendaItem),
    Remove(i64),
}

fn kind_of(s: &str) -> Option<AgendaKind> {
    Some(match s {
        "remind" | "reminder" => AgendaKind::Remind,
        "do" | "task" => AgendaKind::Do,
        "morning" => AgendaKind::Morning,
        "report" => AgendaKind::Report,
        _ => return None,
    })
}

fn every_of(s: &str) -> Option<AgendaEvery> {
    Some(match s {
        "once" | "" => AgendaEvery::Once,
        "day" | "daily" => AgendaEvery::Day,
        "week" | "weekly" => AgendaEvery::Week,
        "month" | "monthly" => AgendaEvery::Month,
        _ => return None,
    })
}

/// What the agent wants to do in the agenda, `items` as it was given to it. What cannot be done is
/// said, for the user to see it: a reminder that silently does not exist is worse than none.
pub fn read(list: &[Value], items: &[AgendaItem], area: Option<&ChatArea>, now: NaiveDateTime) -> (Vec<Op>, Vec<String>) {
    let (mut ops, mut wrong) = (Vec::new(), Vec::new());
    for v in list {
        let text = |k: &str| v[k].as_str().map(str::trim);
        // The number may come as a text.
        let there = v["n"].as_u64().or_else(|| text("n")?.parse().ok()).and_then(|n| items.get((n as usize).checked_sub(1)?));
        let op = text("op").unwrap_or("add");
        let old = match (op, there) {
            ("add", _) => None,
            ("remove", Some(i)) => {
                ops.push(Op::Remove(i.id));
                continue;
            }
            ("change", Some(i)) => Some(i.clone()),
            _ => {
                wrong.push(tr("That one was not found in the agenda.", "Eso no se encontró en la agenda.").to_string());
                continue;
            }
        };
        let fresh = AgendaItem { id: 0, kind: AgendaKind::Remind, text: String::new(), at: String::new(), every: AgendaEvery::Once, days: Vec::new(), day: 0, area: area.cloned() };
        let mut i = old.clone().unwrap_or(fresh);
        if let Some(k) = text("kind").and_then(kind_of) {
            i.kind = k;
        }
        if let Some(t) = text("text").filter(|t| !t.is_empty()) {
            i.text = t.chars().take(TEXT_MAX).collect();
        }
        if let Some(e) = text("every").and_then(every_of) {
            i.every = e;
        }
        if let Some(d) = v["days"].as_array() {
            i.days = d.iter().filter_map(Value::as_u64).filter_map(|d| u8::try_from(d).ok()).collect();
        }
        if let Some(t) = text("at").filter(|t| !t.is_empty()) {
            i.at = t.into();
        }
        let named = if i.text.is_empty() { String::new() } else { format!("«{}»: ", crate::notebook::clip(&i.text, 80)) };
        if i.text.is_empty() && matches!(i.kind, AgendaKind::Remind | AgendaKind::Do) {
            wrong.push(tr("It was not planned: what it is about was not understood.", "No quedó programado: no se entendió qué es.").into());
            continue;
        }
        let Some(first) = parse_at(&i.at) else {
            wrong.push(
                named
                    + tr(
                        "it was not planned, because the day or the time was not understood. Say it again.",
                        "no quedó programado, porque no se entendió el día o la hora. Dilo de nuevo.",
                    ),
            );
            continue;
        };
        let kept = old.as_ref().is_some_and(|o| o.at == i.at && o.every == i.every);
        if !kept {
            tidy(&mut i, first);
        } else {
            i.days.retain(|d| (1..=7).contains(d));
        }
        // The day it says may not be one of the ones it repeats on, or have gone by.
        let first = match next(&AgendaItem { at: at(first), ..i.clone() }, first.max(now) - Duration::minutes(1)) {
            Some(t) => t,
            None if first >= now - Duration::minutes(2) => first,
            None => {
                wrong.push(named + tr("it was not planned, because that time has gone by. Say another one.", "no quedó programado, porque esa hora ya pasó. Di otra."));
                continue;
            }
        };
        i.at = at(first);
        ops.push(match old {
            Some(o) => Op::Change(o.id, i),
            None => Op::Add(i),
        });
    }
    (ops, wrong)
}

// ---------------- what is kept ----------------

impl Saved {
    fn id(&mut self) -> i64 {
        self.last_id = now_ms().max(self.last_id + 1);
        self.last_id
    }

    fn sort(&mut self) {
        self.items.sort_by(|a, b| a.at.cmp(&b.at).then(a.id.cmp(&b.id)));
    }

    /// Does what an answer says and returns what is shown of it and how to take it back.
    fn apply(&mut self, ops: Vec<Op>) -> (Vec<AgendaChange>, Vec<Before>) {
        let (mut did, mut before) = (Vec::new(), Vec::new());
        for op in ops {
            match op {
                Op::Add(i) if self.items.len() < MAX_ITEMS => {
                    // There is one of each: asked for again, it only changes its time.
                    let same = self.items.iter().position(|o| o.kind == i.kind && matches!(i.kind, AgendaKind::Morning | AgendaKind::Report));
                    let i = match same {
                        Some(at) => AgendaItem { id: self.items[at].id, ..i },
                        None => AgendaItem { id: self.id(), ..i },
                    };
                    before.push((i.id, same.map(|at| self.items.remove(at))));
                    did.push(AgendaChange { did: if same.is_some() { AgendaDid::Changed } else { AgendaDid::Added }, item: i.clone() });
                    self.items.push(i);
                }
                Op::Add(_) => {}
                Op::Change(id, i) => {
                    if let Some(old) = self.items.iter_mut().find(|o| o.id == id) {
                        before.push((id, Some(std::mem::replace(old, i.clone()))));
                        did.push(AgendaChange { did: AgendaDid::Changed, item: i });
                    }
                }
                Op::Remove(id) => {
                    if let Some(at) = self.items.iter().position(|o| o.id == id) {
                        let old = self.items.remove(at);
                        did.push(AgendaChange { did: AgendaDid::Removed, item: old.clone() });
                        before.push((id, Some(old)));
                    }
                }
            }
        }
        self.sort();
        (did, before)
    }

    /// Leaves the items as they were. One whose time went by meanwhile does not come back to ring
    /// at once.
    fn put_back(&mut self, before: &[Before], now: NaiveDateTime) {
        for (id, was) in before.iter().rev() {
            self.items.retain(|i| i.id != *id);
            if let Some(mut i) = was.clone() {
                let gone = parse_at(&i.at).is_none_or(|t| t < now);
                match next(&i, now).filter(|_| gone) {
                    Some(t) => i.at = at(t),
                    None if gone => continue,
                    None => {}
                }
                self.items.push(i);
            }
        }
        self.sort();
    }

    /// What goes off at `now`: each one is set for its next time or leaves the agenda.
    fn fire(&mut self, now: NaiveDateTime) -> Vec<Fired> {
        let mut out = Vec::new();
        for mut i in std::mem::take(&mut self.items) {
            let Some(t) = parse_at(&i.at) else { continue };
            if t > now {
                self.items.push(i);
                continue;
            }
            let following = next(&i, now);
            match i.kind {
                AgendaKind::Remind => {
                    let due = AgendaDue { id: self.id(), text: i.text.clone(), at: i.at.clone(), item: if following.is_some() { i.id } else { 0 } };
                    // One that repeats does not pile up: only its last time is left to do.
                    self.due.retain(|d| d.item == 0 || d.item != due.item);
                    self.due.push(due.clone());
                    out.push(Fired::Ring(due));
                }
                AgendaKind::Morning if now - t > Duration::hours(MORNING_FOR) => {}
                _ => out.push(Fired::Run(i.clone())),
            }
            if let Some(t) = following {
                i.at = at(t);
                self.items.push(i);
            }
        }
        self.sort();
        out
    }

    /// A reminder that has rung is done or, with `minutes`, rings again later.
    fn seen(&mut self, id: i64, minutes: Option<u32>, now: NaiveDateTime) -> bool {
        let Some(at_) = self.due.iter().position(|d| d.id == id) else { return false };
        let d = self.due.remove(at_);
        if let Some(m) = minutes {
            let t = match m {
                // Tomorrow, at the time it was for.
                0 => (now.date() + Duration::days(1)).and_time(parse_at(&d.at).map_or(NaiveTime::MIN, |t| t.time())),
                m => now + Duration::minutes(i64::from(m.min(60 * 24 * 30))),
            };
            let id = self.id();
            self.items.push(AgendaItem { id, kind: AgendaKind::Remind, text: d.text, at: at(t), every: AgendaEvery::Once, days: Vec::new(), day: 0, area: None });
            self.sort();
        }
        true
    }
}

/// How the summary of the morning or of the week is set in Settings.
#[derive(Deserialize, Clone, Debug, specta::Type)]
pub struct AgendaAuto {
    pub kind: AgendaKind,
    pub on: bool,
    /// "08:30".
    pub time: String,
    pub days: Vec<u8>,
}

impl Agenda {
    pub fn load(data_dir: &Path) -> Self {
        let file = data_dir.join("agenda.json");
        let saved = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Agenda { file, saved: Mutex::new(saved) }
    }

    fn edit<T>(&self, f: impl FnOnce(&mut Saved) -> T) -> T {
        let mut s = lock(&self.saved);
        let r = f(&mut s);
        let done = serde_json::to_vec(&*s).map_err(|e| e.to_string()).and_then(|b| write_atomic(&self.file, &b).map_err(|e| e.to_string()));
        if let Err(e) = done {
            crate::util::log(format!("Could not save the agenda: {e}"));
        }
        r
    }

    pub fn items(&self) -> Vec<AgendaItem> {
        lock(&self.saved).items.clone()
    }

    pub fn due(&self) -> Vec<AgendaDue> {
        lock(&self.saved).due.clone()
    }

    pub fn by(&self) -> Option<ChatBy> {
        lock(&self.saved).by.clone()
    }

    /// From now on this one answers what is planned.
    pub fn set_by(&self, by: &ChatBy) {
        // What it is about goes with each task, and they never do more than read.
        let by = ChatBy { area: None, mode: Default::default(), ..by.clone() };
        if self.by().as_ref() != Some(&by) {
            self.edit(|s| s.by = Some(by));
        }
    }

    pub fn groups(&self) -> Vec<ChatArea> {
        lock(&self.saved).groups.clone()
    }

    pub fn set_groups(&self, groups: Vec<ChatArea>) {
        if self.groups() != groups {
            self.edit(|s| s.groups = groups);
        }
    }

    pub fn apply(&self, ops: Vec<Op>) -> (Vec<AgendaChange>, Vec<Before>) {
        if ops.is_empty() {
            return Default::default();
        }
        self.edit(|s| s.apply(ops))
    }

    pub fn put_back(&self, before: &[Before]) {
        if !before.is_empty() {
            self.edit(|s| s.put_back(before, now()));
        }
    }

    pub fn fire(&self) -> Vec<Fired> {
        let now = now();
        // Asked every few seconds: nothing is written when there is nothing to do.
        if !lock(&self.saved).items.iter().any(|i| parse_at(&i.at).is_none_or(|t| t <= now)) {
            return Vec::new();
        }
        self.edit(|s| s.fire(now))
    }

    pub fn seen(&self, id: i64, minutes: Option<u32>) -> bool {
        self.edit(|s| s.seen(id, minutes, now()))
    }

    pub fn remove(&self, id: i64) {
        self.edit(|s| s.items.retain(|i| i.id != id));
    }

    /// Turns the summary of the morning or of the week on or off, or changes its time.
    pub fn set_auto(&self, a: &AgendaAuto) -> Result<()> {
        if !matches!(a.kind, AgendaKind::Morning | AgendaKind::Report) {
            crate::bail!("{}", tr("That is not a summary", "Eso no es un resumen"));
        }
        let time = NaiveTime::parse_from_str(a.time.trim(), "%H:%M").map_err(|_| tr("Choose a time", "Elige una hora"))?;
        let now = now();
        self.edit(|s| {
            let old = s.items.iter().position(|i| i.kind == a.kind).map(|at| s.items.remove(at));
            if !a.on {
                return;
            }
            let id = old.as_ref().map_or_else(|| s.id(), |o| o.id);
            let mut i = AgendaItem {
                id,
                kind: a.kind,
                text: String::new(),
                at: at(now.date().and_time(time)),
                every: AgendaEvery::Week,
                days: a.days.clone(),
                day: 0,
                area: old.and_then(|o| o.area),
            };
            tidy(&mut i, now);
            if let Some(t) = next(&i, now) {
                i.at = at(t);
                s.items.push(i);
            }
            s.sort();
        });
        Ok(())
    }
}

/// The hour of the day as a number, for what depends on it.
pub fn hour(t: NaiveDateTime) -> u32 {
    t.hour()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn t(s: &str) -> NaiveDateTime {
        parse_at(s).unwrap()
    }

    #[test]
    fn the_clock_is_to_the_nearest_minute() {
        let at = |s: i64| clock(t("2026-12-23T10:07") + chrono::Duration::seconds(s));
        assert_eq!((at(10), at(50)), ("10:07".into(), "10:08".into()));
        assert_eq!(clock(t("2026-12-23T23:59") + chrono::Duration::seconds(45)), "23:59");
    }

    /// A Wednesday.
    fn noon() -> NaiveDateTime {
        t("2026-12-23T12:00")
    }

    fn item(kind: AgendaKind, at: &str, every: AgendaEvery, days: &[u8]) -> AgendaItem {
        let mut i = AgendaItem { id: 0, kind, text: "call Ana".into(), at: at.into(), every, days: days.into(), day: 0, area: None };
        tidy(&mut i, t(at));
        i
    }

    fn with(items: Vec<AgendaItem>) -> Saved {
        let mut s = Saved::default();
        s.apply(items.into_iter().map(Op::Add).collect());
        s
    }

    #[test]
    fn the_next_time_of_each_one() {
        let after = |every, days: &[u8], first: &str, from: &str| next(&item(AgendaKind::Remind, first, every, days), t(from)).map(at).unwrap_or_default();
        assert_eq!(after(AgendaEvery::Once, &[], "2026-12-23T15:00", "2026-12-23T16:00"), "");
        assert_eq!(after(AgendaEvery::Day, &[], "2026-12-23T15:00", "2026-12-23T15:00"), "2026-12-24T15:00");
        // Monday to Friday: from Friday to Monday.
        assert_eq!(after(AgendaEvery::Week, &[1, 2, 3, 4, 5], "2026-12-25T09:00", "2026-12-25T09:00"), "2026-12-28T09:00");
        assert_eq!(after(AgendaEvery::Week, &[], "2026-12-23T15:00", "2026-12-23T15:00"), "2026-12-30T15:00", "the day it starts on");
        // Off for days: only the next one that is to come.
        assert_eq!(after(AgendaEvery::Day, &[], "2026-12-01T08:00", "2026-12-23T12:00"), "2026-12-24T08:00");
        // A month without that day, and then one with it.
        assert_eq!(after(AgendaEvery::Month, &[], "2027-01-31T08:00", "2027-01-31T08:00"), "2027-02-28T08:00");
        let mut feb = item(AgendaKind::Remind, "2027-01-31T08:00", AgendaEvery::Month, &[]);
        feb.at = "2027-02-28T08:00".into();
        assert_eq!(next(&feb, t("2027-02-28T08:00")).map(at).unwrap(), "2027-03-31T08:00");
    }

    #[test]
    fn what_the_agent_says_is_checked() {
        let items = [item(AgendaKind::Remind, "2026-12-24T10:00", AgendaEvery::Once, &[])];
        let read = |v: Value| read(v.as_array().unwrap(), &items, None, noon());
        let (ops, wrong) = read(json!([
            {"op":"add","kind":"remind","text":"pay","at":"2026-12-24T15:00","every":"once"},
            {"op":"add","kind":"do","text":"tell me what is not pushed","at":"2026-12-23T17:00","every":"week","days":[5]},
            {"op":"change","n":"1","at":"2026-12-24 16:30:00"},
            {"op":"remove","n":1}
        ]));
        assert!(wrong.is_empty(), "{wrong:?}");
        let [Op::Add(pay), Op::Add(look), Op::Change(0, later), Op::Remove(0)] = &ops[..] else { panic!("{ops:?}") };
        assert_eq!((pay.at.as_str(), pay.kind), ("2026-12-24T15:00", AgendaKind::Remind));
        assert_eq!((look.at.as_str(), &look.days[..]), ("2026-12-25T17:00", &[5][..]), "the first Friday, though it said Wednesday");
        assert_eq!((later.at.as_str(), later.text.as_str()), ("2026-12-24T16:30", "call Ana"), "only what changes");
        // Nothing is lost in silence.
        let (ops, wrong) = read(json!([
            {"op":"add","kind":"remind","text":"pay","at":"tomorrow"},
            {"op":"add","kind":"remind","text":"pay","at":"2026-12-23T09:00"},
            {"op":"add","kind":"remind","text":"","at":"2026-12-24T09:00"},
            {"op":"remove","n":7}
        ]));
        assert!(ops.is_empty() && wrong.len() == 4 && wrong[0].contains("«pay»") && wrong[1].contains("gone by"), "{wrong:?}");
        // One that repeats and whose hour of today went by starts on its next day.
        let (ops, _) = read(json!([{"kind":"remind","text":"stretch","at":"2026-12-23T09:00","every":"day"}]));
        assert!(matches!(&ops[..], [Op::Add(i)] if i.at == "2026-12-24T09:00"), "{ops:?}");
    }

    #[test]
    fn it_rings_once_and_waits_for_the_user() {
        let mut s = with(vec![item(AgendaKind::Remind, "2026-12-23T12:00", AgendaEvery::Once, &[]), item(AgendaKind::Remind, "2026-12-23T12:01", AgendaEvery::Once, &[])]);
        assert!(s.fire(t("2026-12-23T11:59")).is_empty());
        let out = s.fire(noon());
        assert!(matches!(&out[..], [Fired::Ring(d)] if d.text == "call Ana" && d.item == 0));
        assert!(s.fire(noon()).is_empty() && s.due.len() == 1 && s.items.len() == 1);
        // Put off, it rings again; done, it is gone.
        let id = s.due[0].id;
        assert!(s.seen(id, Some(10), noon()) && s.due.is_empty() && !s.seen(id, None, noon()));
        assert_eq!(s.items.iter().map(|i| i.at.as_str()).collect::<Vec<_>>(), ["2026-12-23T12:01", "2026-12-23T12:10"]);
        assert_eq!(s.fire(t("2026-12-23T12:30")).len(), 2);
        let id = s.due[1].id;
        s.seen(id, Some(0), t("2026-12-23T12:30"));
        assert_eq!(s.items[0].at, "2026-12-24T12:10", "tomorrow at the time it was for");
    }

    #[test]
    fn after_days_off_each_one_goes_off_once() {
        let mut s = with(vec![
            item(AgendaKind::Remind, "2026-12-18T09:00", AgendaEvery::Day, &[]),
            item(AgendaKind::Do, "2026-12-18T17:00", AgendaEvery::Week, &[5]),
            item(AgendaKind::Morning, "2026-12-18T08:30", AgendaEvery::Week, &[1, 2, 3, 4, 5]),
        ]);
        let out = s.fire(noon());
        assert!(matches!(&out[..], [Fired::Ring(_), Fired::Run(i)] if i.kind == AgendaKind::Do), "{out:?}");
        assert_eq!(s.items.iter().map(|i| i.at.as_str()).collect::<Vec<_>>(), ["2026-12-24T08:30", "2026-12-24T09:00", "2026-12-25T17:00"]);
        // The one that repeats does not pile up.
        s.fire(t("2026-12-24T09:00"));
        assert!(s.due.len() == 1 && s.due[0].at == "2026-12-24T09:00");
        // In its time, the morning is told.
        let mut s = with(vec![item(AgendaKind::Morning, "2026-12-23T08:30", AgendaEvery::Day, &[])]);
        assert_eq!(s.fire(t("2026-12-23T09:15")).len(), 1);
    }

    #[test]
    fn what_an_answer_did_is_taken_back() {
        let mut s = with(vec![item(AgendaKind::Remind, "2026-12-24T10:00", AgendaEvery::Once, &[]), item(AgendaKind::Morning, "2026-12-24T08:30", AgendaEvery::Day, &[])]);
        let was = s.items.clone();
        let (morning, call) = (was[0].id, was[1].id);
        let (did, before) = s.apply(vec![
            Op::Add(item(AgendaKind::Remind, "2026-12-26T10:00", AgendaEvery::Once, &[])),
            Op::Change(call, AgendaItem { at: "2026-12-24T11:00".into(), ..was[1].clone() }),
            Op::Add(item(AgendaKind::Morning, "2026-12-24T07:00", AgendaEvery::Day, &[])),
            Op::Remove(9),
        ]);
        assert_eq!(did.iter().map(|d| d.did).collect::<Vec<_>>(), [AgendaDid::Added, AgendaDid::Changed, AgendaDid::Changed]);
        assert!(s.items.len() == 3 && s.items[0].id == morning && s.items[0].at.ends_with("07:00"), "there is one morning");
        s.put_back(&before, noon());
        assert_eq!(s.items, was);
        // Removed and put back when its time has gone by: it does not ring at once.
        let (_, before) = s.apply(vec![Op::Remove(call), Op::Remove(morning)]);
        s.put_back(&before, t("2026-12-24T12:00"));
        assert_eq!(s.items.iter().map(|i| i.at.as_str()).collect::<Vec<_>>(), ["2026-12-25T08:30"]);
    }

    #[test]
    fn it_is_kept_and_set_in_settings() {
        let dir = std::env::temp_dir().join(format!("vertice-agenda-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = Agenda::load(&dir);
        let auto = |on, time: &str| AgendaAuto { kind: AgendaKind::Morning, on, time: time.into(), days: vec![1, 2, 3, 4, 5, 6, 7] };
        a.set_auto(&auto(true, "08:30")).unwrap();
        a.set_auto(&auto(true, "07:15")).unwrap();
        let items = Agenda::load(&dir).items();
        assert!(items.len() == 1 && items[0].at.ends_with("T07:15") && parse_at(&items[0].at).unwrap() > now(), "{items:?}");
        assert!(a.set_auto(&auto(true, "late")).is_err() && a.set_auto(&AgendaAuto { kind: AgendaKind::Do, ..auto(true, "08:00") }).is_err());
        assert!(a.fire().is_empty());
        a.set_auto(&auto(false, "07:15")).unwrap();
        assert!(Agenda::load(&dir).items().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn how_it_is_told() {
        let mut report = item(AgendaKind::Report, "2026-12-25T17:00", AgendaEvery::Week, &[5]);
        report.text.clear();
        let due = AgendaDue { id: 1, text: "pay".into(), at: "2026-12-23T11:00".into(), item: 0 };
        assert_eq!(
            told(&[item(AgendaKind::Remind, "2026-12-24T15:00", AgendaEvery::Once, &[]), report], &[due]),
            "1. Thursday 2026-12-24T15:00 (once) remind: call Ana\n2. Friday 2026-12-25T17:00 (every Friday) report: what the user did in the week\n- It rang at 2026-12-23T11:00 and is still to be done: pay\n"
        );
        assert_eq!(when(t("2026-12-23T15:00"), noon()), "today at 15:00");
        assert_eq!(when(t("2026-12-24T09:05"), noon()), "tomorrow, Thursday 2026-12-24, at 09:05");
        assert_eq!((when(t("2026-12-22T09:05"), noon()), when(t("2026-12-28T09:05"), noon())), ("yesterday at 09:05".into(), "Monday 2026-12-28 at 09:05".into()));
    }
}
