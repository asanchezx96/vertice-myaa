//! Estimated cost from the list API prices in ui/prices.json (the same table the panel
//! uses; it reaches the panel inside the state as `prices`). Used here for the weekly
//! summary notification.
use std::sync::OnceLock;

use serde::Deserialize;
use serde_json::Value;

use crate::usage::Counts;

pub const TABLE: &str = include_str!("../../ui/prices.json");

#[derive(Deserialize)]
struct Row {
    re: String,
    i: f64,
    o: f64,
    cr: f64,
    cw: f64,
}

#[derive(Deserialize)]
struct Table {
    models: Vec<Row>,
}

fn rows() -> &'static Vec<(regex_lite::Regex, Row)> {
    static R: OnceLock<Vec<(regex_lite::Regex, Row)>> = OnceLock::new();
    R.get_or_init(|| {
        let t: Table = serde_json::from_str(TABLE).unwrap_or(Table { models: Vec::new() });
        t.models.into_iter().filter_map(|r| regex_lite::Regex::new(&r.re).ok().map(|re| (re, r))).collect()
    })
}

/// The table as JSON, for the panel.
pub fn table_json() -> Value {
    static V: OnceLock<Value> = OnceLock::new();
    V.get_or_init(|| serde_json::from_str(TABLE).unwrap_or(Value::Null)).clone()
}

/// "Gemini 4 Neon (Medium)" → "gemini-4-neon" (same as pricing.js).
pub fn norm(model: &str) -> String {
    let mut s = String::new();
    let mut depth = 0;
    for c in model.to_lowercase().chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = (depth - 1).max(0),
            _ if depth > 0 => {}
            c => s.push(c),
        }
    }
    let mut out = String::new();
    for c in s.trim().chars() {
        if c.is_whitespace() || c == '.' || c == '_' {
            if !out.ends_with('-') {
                out.push('-');
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// USD for these counts of `model`; None when the model has no known price.
pub fn cost(model: &str, c: &Counts) -> Option<f64> {
    let n = norm(model);
    let (_, p) = rows().iter().find(|(re, _)| re.is_match(&n))?;
    Some((c.input as f64 * p.i + c.out as f64 * p.o + c.cr as f64 * p.cr + c.cw as f64 * p.cw) / 1e6)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_matches_as_the_panel() {
        assert_eq!(norm("Gemini 4 Neon (Medium)"), "gemini-4-neon");
        assert_eq!(norm("gpt-6.2-sol"), "gpt-6-2-sol");
        let m = Counts { input: 1_000_000, out: 1_000_000, cr: 1_000_000, cw: 1_000_000, n: 1 };
        assert_eq!(cost("claude-opus-5-5", &m), Some(4.0 + 20.0 + 0.2 + 5.0));
        assert_eq!(cost("claude-opus-4-1-20250805", &m).map(|v| v.round()), Some(110.0));
        assert_eq!(cost("Gemini 3.8 Flash (High)", &m).map(|v| (v * 1000.0).round()), Some(5325.0));
        assert_eq!(cost("codex-auto-review", &m), None);
    }
}
