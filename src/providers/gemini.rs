//! Gemini CLI. Unofficial Code Assist quota (per model, daily) with the CLI's OAuth token.
//! The token lives about an hour and only the CLI refreshes it; when expired we say so.
//! Method reference: steipete/CodexBar `Providers/Gemini/GeminiStatusProbe.swift`.

use super::{Detect, Login, Provider};
use crate::model::{DAY, Report, Source, Status, Window};
use crate::util;
use serde_json::{Value, json};

pub struct Gemini;
pub static P: Gemini = Gemini;
const KIND: &str = "gemini";
const NAME: &str = "Gemini CLI";
const BASE: &str = "https://cloudcode-pa.googleapis.com/v1internal";

// `~/.gemini` alone is not evidence: Antigravity CLI shares it.
const D: Detect = Detect {
    bins: &["gemini"],
    dirs: &[".gemini/oauth_creds.json"],
    login: &[
        Login::Json(".gemini/oauth_creds.json", &["access_token", "refresh_token"]),
        Login::Env("GEMINI_API_KEY"),
    ],
};

pub fn parse(body: &Value) -> Vec<Window> {
    body.get("buckets")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|b| {
            let left = util::get_num(b, "remainingFraction")?;
            let label = util::get_str(b, "modelId").unwrap_or("Daily");
            Some(Window::new(label, (1.0 - left) * 100.0, util::get_epoch(b, "resetTime"), Some(DAY)))
        })
        .collect()
}

impl Provider for Gemini {
    fn kind(&self) -> &'static str {
        KIND
    }
    fn name(&self) -> &'static str {
        NAME
    }
    fn fetch(&self) -> Option<Report> {
        if let Some(r) = super::gate(&D, KIND, NAME) {
            return r;
        }
        let creds = util::read_json(&util::home_path(".gemini/oauth_creds.json")).unwrap_or_default();
        let acct = util::get_str(&creds, "id_token").and_then(|t| util::jwt_claims(t)["email"].as_str().map(str::to_string));
        let Some(tok) = util::get_str(&creds, "access_token") else {
            return Some(Report::new(KIND, NAME, Status::NoInfo).note("API key: no plan limits."));
        };
        if util::get_epoch(&creds, "expiry_date").is_some_and(|e| e < util::now()) {
            return Some(
                Report::new(KIND, NAME, Status::NoInfo)
                    .account(acct)
                    .note("Login token expired. Run `gemini` once to refresh it."),
            );
        }
        let bearer = format!("Bearer {tok}");
        let h = [("Authorization", bearer.as_str())];
        let (s, load) = util::http_post(
            &format!("{BASE}:loadCodeAssist"),
            &h,
            &json!({"metadata": {"ideType": "GEMINI_CLI", "pluginType": "GEMINI"}}),
        );
        let project = load
            .as_ref()
            .and_then(|l| util::get_str(l, "cloudaicompanionProject").or_else(|| util::get_str(l, "cloudaicompanionProject.id")));
        let body = project.map_or_else(|| json!({}), |p| json!({"project": p}));
        let (s2, quota) = if s == 200 {
            util::http_post(&format!("{BASE}:retrieveUserQuota"), &h, &body)
        } else {
            (s, None)
        };
        let wins = quota.filter(|_| s2 == 200).map(|q| parse(&q)).unwrap_or_default();
        Some(if wins.is_empty() {
            Report::new(KIND, NAME, Status::Error)
                .account(acct)
                .note(util::http_error("gemini", s2))
        } else {
            Report::ok(KIND, NAME, acct, wins, Source::Api)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buckets() {
        let w = parse(&json!({"buckets": [{"modelId": "gemini-2.5-pro", "remainingFraction": 0.9, "resetTime": "2099-01-01T00:00:00Z"}]}));
        assert_eq!(w[0].label, "gemini-2.5-pro");
        assert!((w[0].percent - 10.0).abs() < 1e-9);
    }
}
