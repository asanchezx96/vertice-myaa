//! Gemini (Antigravity): who is signed in, the plan and the quotas, asked to the local
//! Antigravity language server (so they only exist while Antigravity is running). Its login
//! is never read.
use std::fs;
use std::time::Duration;

use serde_json::{json, Value};

use super::{http_json, LimitWindow, Live};
use crate::paths;
use crate::util::{iso_to_ms, mtime_ms, read_json, str_at, Result};

#[cfg(windows)]
fn alive(pid: u64) -> bool { crate::win::process_alive(pid as u32) }
#[cfg(not(windows))]
fn alive(_: u64) -> bool { true }

pub fn live() -> Result<Live> {
    let dir = &paths::get().gemini_daemon;
    let mut hubs: Vec<(i64, std::path::PathBuf)> = fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| {
                    let n = e.file_name().to_string_lossy().into_owned();
                    n.starts_with("hub_") && n.ends_with(".json") && n[4..n.len() - 5].bytes().all(|b| b.is_ascii_digit())
                })
                .map(|e| (mtime_ms(&e.path()).unwrap_or(0), e.path()))
                .collect()
        })
        .unwrap_or_default();
    hubs.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, f) in hubs.into_iter().take(6) {
        let Some(h) = read_json(&f) else { continue };
        let Some(port) = h.get("httpPort").and_then(Value::as_u64) else { continue };
        if !h.get("pid").and_then(Value::as_u64).is_some_and(alive) {
            continue;
        }
        let url = format!("http://127.0.0.1:{port}/exa.language_server_pb.LanguageServerService/GetUserStatus");
        let csrf = str_at(&h, &["csrfToken"]).unwrap_or("");
        let body = json!({ "metadata": { "ideName": "antigravity", "extensionName": "antigravity", "locale": "es" } });
        let Ok(j) = http_json(
            &url,
            &[("Content-Type", "application/json"), ("Connect-Protocol-Version", "1"), ("X-Codeium-Csrf-Token", csrf)],
            Some(&body),
            Duration::from_secs(4),
        ) else {
            continue; // try the next hub
        };
        let us = j.get("userStatus").cloned().unwrap_or(Value::Null);
        let ps = us.get("planStatus").cloned().unwrap_or(Value::Null);
        let models = us
            .pointer("/cascadeModelConfigData/clientModelConfigs")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let windows = models
            .iter()
            .filter_map(|m| {
                let q = m.get("quotaInfo")?;
                let label = str_at(m, &["label"]).unwrap_or("").to_string();
                let remaining = q.get("remainingFraction").and_then(Value::as_f64).unwrap_or(1.0);
                Some(LimitWindow {
                    key: label.clone(),
                    label,
                    pct: ((1.0 - remaining) * 1000.0).round() / 10.0,
                    resets_at: str_at(q, &["resetTime"]).and_then(iso_to_ms),
                    minutes: None,
                    eta: None,
                })
            })
            .collect();
        let mut extra = Vec::new();
        for (k, name) in [("availablePromptCredits", "prompt"), ("availableFlowCredits", "flow")] {
            if let Some(v) = ps.get(k).filter(|v| !v.is_null()) {
                extra.push(format!("{} {name}: {}", crate::i18n::tr("Credits", "Créditos"), v.to_string().trim_matches('"')));
            }
        }
        return Ok(Live {
            windows,
            extra,
            plan: str_at(&ps, &["planInfo", "planName"]).map(str::to_string),
            email: str_at(&us, &["email"]).map(str::to_string),
        });
    }
    Err(crate::i18n::tr("Antigravity is not open: no live quota data", "Antigravity no está abierto: sin datos de cuota en vivo").into())
}
