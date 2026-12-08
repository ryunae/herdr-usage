//! GitHub Copilot CLI. Monthly premium-request quota from copilot_internal/user. The token
//! is taken only from the environment (COPILOT_GITHUB_TOKEN, GH_TOKEN, GITHUB_TOKEN): reading
//! the `copilot-cli` Keychain item would pop a macOS permission prompt, so it is only
//! checked for existence. Method reference: steipete/CodexBar `Providers/Copilot/`.

use super::{Detect, Login, Provider};
use crate::model::{MONTH, Report, Source, Status, Window};
use crate::util;
use serde_json::Value;

pub struct Copilot;
pub static P: Copilot = Copilot;
const KIND: &str = "copilot";
const NAME: &str = "GitHub Copilot";
const ENV: [&str; 3] = ["COPILOT_GITHUB_TOKEN", "GH_TOKEN", "GITHUB_TOKEN"];

const D: Detect = Detect {
    bins: &["copilot"],
    dirs: &[],
    login: &[
        Login::Env("COPILOT_GITHUB_TOKEN"),
        Login::Env("GH_TOKEN"),
        Login::Env("GITHUB_TOKEN"),
        Login::Keychain("copilot-cli"),
        Login::Json(".copilot/config.json", &["loggedInUsers"]),
    ],
};

pub fn parse(body: &Value) -> Vec<Window> {
    let reset = util::get_epoch(body, "quota_reset_date");
    [("premium_interactions", "Month (premium)"), ("chat", "Month (chat)")]
        .iter()
        .filter_map(|(k, label)| {
            let q = util::get(body, &format!("quota_snapshots.{k}"))?;
            if q.get("unlimited").and_then(Value::as_bool) == Some(true) {
                return None;
            }
            Some(Window::new(
                *label,
                100.0 - util::get_num(q, "percent_remaining")?,
                reset,
                Some(MONTH),
            ))
        })
        .collect()
}

impl Provider for Copilot {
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
        let Some(tok) = ENV.iter().find_map(|e| std::env::var(e).ok().filter(|v| !v.is_empty())) else {
            return Some(Report::new(KIND, NAME, Status::NoInfo).note("Set GH_TOKEN to show the monthly quota."));
        };
        let auth = format!("token {tok}");
        let (s, body) = util::http_get(
            "https://api.github.com/copilot_internal/user",
            &[
                ("Authorization", &auth),
                ("Editor-Version", "vscode/1.96.2"),
                ("Editor-Plugin-Version", "copilot-chat/0.26.7"),
                ("X-Github-Api-Version", "2025-04-01"),
            ],
        );
        let wins = body.filter(|_| s == 200).map(|b| parse(&b)).unwrap_or_default();
        Some(match (wins.is_empty(), s) {
            (false, _) => Report::ok(KIND, NAME, None, wins, Source::Api),
            (true, 200) => Report::new(KIND, NAME, Status::NoInfo).note("Unlimited plan or no quota reported."),
            (true, s) => Report::new(KIND, NAME, Status::Error).note(util::http_error("copilot", s)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn premium_quota() {
        let body = json!({"quota_reset_date": "2099-01-01", "quota_snapshots": {"premium_interactions": {"percent_remaining": 80.0, "unlimited": false}, "chat": {"unlimited": true}}});
        let w = parse(&body);
        assert_eq!(w.len(), 1);
        assert_eq!((w[0].percent, w[0].resets_at), (20.0, util::iso_to_epoch("2099-01-01")));
    }
}
