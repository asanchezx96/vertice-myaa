//! Shared types for the plan limits, and Gemini (Antigravity), whose quotas come from its
//! local language server. Claude and Codex limits are read from their own files
//! (accounts.rs): no logins are read or kept by this app.
pub mod gemini;

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

use crate::util::{AppError, Result};

#[derive(Serialize, Clone, Debug, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LimitWindow {
    pub key: String,
    pub label: String,
    /// Share of the limit used, 0–100.
    #[specta(type = specta_typescript::Number)]
    pub pct: f64,
    pub resets_at: Option<i64>,
    /// Length of the window (300 = 5 h, 10080 = weekly), when the tool says it.
    pub minutes: Option<i64>,
    /// When it would reach 100 % at the pace kept since the window started (only if that
    /// comes before the reset).
    pub eta: Option<i64>,
}

/// Projection for a limit window: the average pace since the window opened (resets_at minus
/// its length), carried forward from the moment of the reading (`at`). None when there is
/// too little to go on, or when the window resets before reaching 100 %.
pub fn eta(pct: f64, resets_at: Option<i64>, minutes: Option<i64>, at: Option<i64>) -> Option<i64> {
    let (resets, len, at) = (resets_at?, minutes? * 60_000, at?);
    if !(5.0..100.0).contains(&pct) || len <= 0 {
        return None;
    }
    let elapsed = at - (resets - len);
    if elapsed < (10 * 60_000).max(len / 50) || elapsed > len {
        return None;
    }
    let t = at + ((100.0 - pct) * elapsed as f64 / pct) as i64;
    (t < resets).then_some(t)
}

#[derive(Default, Serialize, Clone)]
pub struct Live {
    pub windows: Vec<LimitWindow>,
    pub extra: Vec<String>,
    pub plan: Option<String>,
    /// The account the running Antigravity is signed in with.
    pub email: Option<String>,
}

// ---------------- HTTP ----------------

fn agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| {
        let mut b = ureq::AgentBuilder::new().timeout(Duration::from_secs(10));
        if let Ok(tls) = native_tls::TlsConnector::new() {
            b = b.tls_connector(Arc::new(tls));
        }
        b.build()
    })
}

/// GET (body = None) or POST JSON, returning the parsed JSON body.
pub fn http_json(url: &str, headers: &[(&str, &str)], body: Option<&Value>, timeout: Duration) -> Result<Value> {
    let mut req = if body.is_some() { agent().post(url) } else { agent().get(url) }.timeout(timeout);
    for (k, v) in headers {
        req = req.set(k, v);
    }
    let res = match body {
        Some(b) => req.send_json(b),
        None => req.call(),
    };
    match res {
        Ok(r) => r.into_json::<Value>().map_err(|e| AppError(format!("{}: {e}", crate::i18n::tr("Invalid response", "Respuesta no válida")))),
        Err(ureq::Error::Status(code, _)) => Err(AppError(format!("HTTP {code}"))),
        Err(e) => Err(AppError(format!("{}: {}", crate::i18n::tr("No connection", "Sin conexión"), e.kind()))),
    }
}

#[cfg(test)]
mod tests {
    use super::eta;

    const H: i64 = 3_600_000;

    #[test]
    fn projection_from_the_pace_so_far() {
        // 5 h window, 1 h in, 40 % used: 100 % 1.5 h later, before the reset (4 h away).
        assert_eq!(eta(40.0, Some(5 * H), Some(300), Some(H)), Some(H + H * 3 / 2));
        // Same pace but 10 % used: would take 9 h more, after the reset.
        assert_eq!(eta(10.0, Some(5 * H), Some(300), Some(H)), None);
        // Too early in the window (5 min) or nothing used yet: no guess.
        assert_eq!(eta(50.0, Some(5 * H), Some(300), Some(H / 12)), None);
        assert_eq!(eta(2.0, Some(5 * H), Some(300), Some(H)), None);
        // Window length unknown (Gemini).
        assert_eq!(eta(50.0, Some(5 * H), None, Some(H)), None);
    }
}
