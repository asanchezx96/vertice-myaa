//! History of each account's 5 h and weekly limits, to tell whether a plan falls short or
//! is more than needed:
//!  - each time a limit reached 100 % and how long it stayed there (until its reset, or
//!    until the reading says otherwise);
//!  - the highest point of each week.
//!
//! Built from the same readings the panel shows, kept in limit-hits.json for 90 days.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::engine::lock;
use crate::util::{log, now_ms, write_atomic};

const KEEP_MS: i64 = 90 * 86_400_000;
const STATS_MS: i64 = 30 * 86_400_000;
/// From here the tool counts as stopped (readings are rounded).
const FULL: f64 = 99.5;
/// Weekly peaks shown per account.
const WEEKS: usize = 4;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Hit {
    /// "tool|account|window key".
    pub who: String,
    pub label: String,
    pub start: i64,
    pub resets: i64,
    /// When it stopped being at 100 % (None: still is).
    pub end: Option<i64>,
}

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Data {
    pub hits: Vec<Hit>,
    /// "tool|account|resets" → highest % of any weekly window of that week.
    pub peaks: BTreeMap<String, f64>,
}

/// Watched windows of every Claude and Codex account: (tool, account id, window).
fn windows(s: &Value) -> Vec<(&'static str, String, Value, Option<i64>)> {
    let mut out = Vec::new();
    for tool in ["claude", "codex"] {
        for p in s["providers"][tool]["profiles"].as_array().into_iter().flatten() {
            let id = p["id"].as_str().unwrap_or("").to_string();
            for w in p["live"]["windows"].as_array().into_iter().flatten() {
                if matches!(w["minutes"].as_i64(), Some(300) | Some(10080)) {
                    out.push((tool, id.clone(), w.clone(), p["live"]["fetchedAt"].as_i64()));
                }
            }
        }
    }
    out
}

/// Pure part: updates `d` with a state. Returns the hits that just started.
pub fn record(d: &mut Data, s: &Value, now: i64) -> Vec<Hit> {
    let ws = windows(s);
    let mut new = Vec::new();
    // Close the hits whose window reset or dropped below 100 %.
    for h in d.hits.iter_mut().filter(|h| h.end.is_none()) {
        let still = h.resets > now
            && ws.iter().any(|(t, id, w, _)| {
                format!("{t}|{id}|{}", w["key"].as_str().unwrap_or("")) == h.who && w["resetsAt"].as_i64() == Some(h.resets) && w["pct"].as_f64().unwrap_or(0.0) >= FULL
            });
        if !still {
            h.end = Some(now.min(h.resets));
        }
    }
    for (tool, id, w, at) in &ws {
        let Some(resets) = w["resetsAt"].as_i64().filter(|&r| r > now) else { continue };
        let pct = w["pct"].as_f64().unwrap_or(0.0);
        if w["minutes"].as_i64() == Some(10080) {
            let e = d.peaks.entry(format!("{tool}|{id}|{resets}")).or_insert(0.0);
            *e = e.max(pct.min(100.0));
        }
        let who = format!("{tool}|{id}|{}", w["key"].as_str().unwrap_or(""));
        if pct >= FULL && !d.hits.iter().any(|h| h.who == who && h.resets == resets) {
            let h = Hit { who, label: w["label"].as_str().unwrap_or("Limit").into(), start: at.unwrap_or(now).min(now), resets, end: None };
            new.push(h.clone());
            d.hits.push(h);
        }
    }
    d.hits.retain(|h| h.start > now - KEEP_MS);
    d.peaks.retain(|k, _| k.rsplit('|').next().and_then(|r| r.parse::<i64>().ok()).is_some_and(|r| r > now - KEEP_MS));
    new
}

/// A week's highest point: when the week resets and the highest % reached.
#[derive(Serialize, specta::Type, Clone, Debug, PartialEq)]
pub struct WeekPeak {
    pub resets: i64,
    #[specta(type = specta_typescript::Number)]
    pub pct: f64,
}

/// One account's record over the last 30 days.
#[derive(Serialize, specta::Type, Clone, Default, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LimitStat {
    /// Times a limit reached 100 %.
    pub hits: i64,
    /// Time spent at 100 % (ms).
    pub blocked_ms: i64,
    pub longest_ms: i64,
    /// Start of the most recent hit.
    pub last: Option<i64>,
    /// Weekly peaks, newest first.
    pub weeks: Vec<WeekPeak>,
}

/// Per "tool|account": times at 100 % and time stopped in the last 30 days, the longest
/// stop, and the weekly peaks (newest first).
pub fn stats(d: &Data, now: i64) -> BTreeMap<String, LimitStat> {
    let mut out: BTreeMap<String, LimitStat> = BTreeMap::new();
    let acct = |who: &str| who.rsplit_once('|').map_or("", |(a, _)| a).to_string();
    for h in d.hits.iter().filter(|h| h.start > now - STATS_MS) {
        let e = out.entry(acct(&h.who)).or_default();
        let ms = h.end.unwrap_or(now.min(h.resets)) - h.start;
        e.hits += 1;
        e.blocked_ms += ms;
        e.longest_ms = e.longest_ms.max(ms);
        e.last = Some(e.last.unwrap_or(0).max(h.start));
    }
    let mut weeks: BTreeMap<String, Vec<(i64, f64)>> = BTreeMap::new();
    for (k, pct) in &d.peaks {
        let Some((who, r)) = k.rsplit_once('|') else { continue };
        let Ok(r) = r.parse::<i64>() else { continue };
        weeks.entry(who.to_string()).or_default().push((r, *pct));
    }
    for (who, mut list) in weeks {
        list.sort_by_key(|w| std::cmp::Reverse(w.0));
        out.entry(who).or_default().weeks = list.iter().take(WEEKS).map(|&(resets, pct)| WeekPeak { resets, pct }).collect();
    }
    out
}

pub struct Limits {
    file: PathBuf,
    d: Mutex<Data>,
}

impl Limits {
    pub fn load(data_dir: &Path) -> Self {
        let file = data_dir.join("limit-hits.json");
        let d = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Limits { file, d: Mutex::new(d) }
    }

    pub fn stats(&self) -> BTreeMap<String, LimitStat> {
        stats(&lock(&self.d), now_ms())
    }
}

/// Called with every state the app sends out.
pub fn check(app: &AppHandle, s: &Value) {
    let Some(l) = app.try_state::<Limits>() else { return };
    let mut d = lock(&l.d);
    let before = serde_json::to_string(&*d).unwrap_or_default();
    for h in record(&mut d, s, now_ms()) {
        log(format!("Limit at 100%: {} · {}", h.who, h.label));
    }
    let after = serde_json::to_string(&*d).unwrap_or_default();
    if after != before {
        let _ = write_atomic(&l.file, after.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn state(pct: f64, resets: i64, at: i64) -> Value {
        json!({ "providers": { "claude": { "profiles": [{ "id": "w", "live": { "fetchedAt": at, "windows": [
            { "key": "seven_day", "label": "Semanal", "pct": pct, "resetsAt": resets, "minutes": 10080 },
            { "key": "x", "label": "Otro", "pct": 100.0, "resetsAt": resets, "minutes": null },
        ] } }] } } })
    }

    #[test]
    fn a_hit_lasts_until_the_reset_or_the_drop() {
        let h = 3_600_000;
        let now = 1_000 * h;
        let mut d = Data::default();
        assert!(record(&mut d, &state(80.0, now + 10 * h, now), now).is_empty());
        let new = record(&mut d, &state(100.0, now + 10 * h, now + h), now + 2 * h);
        assert_eq!(new.len(), 1, "unwatched windows are left out");
        assert_eq!(new[0].start, now + h, "starts when the tool took the reading");
        assert!(record(&mut d, &state(100.0, now + 10 * h, now + h), now + 3 * h).is_empty(), "once per window");
        // The window resets: the hit ends at the reset, the new week has its own peak.
        record(&mut d, &state(5.0, now + 178 * h, now + 11 * h), now + 12 * h);
        assert_eq!(d.hits[0].end, Some(now + 10 * h));
        let st = stats(&d, now + 12 * h);
        assert_eq!(st["claude|w"].hits, 1);
        assert_eq!(st["claude|w"].blocked_ms, 9 * h);
        let weeks: Vec<f64> = st["claude|w"].weeks.iter().map(|w| w.pct).collect();
        assert_eq!(weeks, [5.0, 100.0]);
        // Old data goes away.
        record(&mut d, &json!({}), now + 100 * 24 * h);
        assert!(d.hits.is_empty() && d.peaks.is_empty());
    }
}
