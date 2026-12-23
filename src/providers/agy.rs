//! Antigravity CLI (`agy`). Asks the CLI itself: `agy usage --json` (it handles its own login).
//! Buckets carry `remainingFraction`; 5-hour and weekly windows.
//! Checked against real `agy usage --json` output; CodexBar's parser was the starting point.

use super::{Detect, Login, Provider};
use crate::model::{HOUR, Report, Source, Status, WEEK, Window};
use crate::util;
use serde_json::Value;
use std::time::Duration;

pub struct Agy;
pub static P: Agy = Agy;
const KIND: &str = "agy";
const NAME: &str = "Antigravity";

const D: Detect = Detect {
    bins: &["agy"],
    dirs: &[],
    login: &[
        Login::Keychain("gemini"),
        Login::File(".gemini/antigravity-cli/antigravity-oauth-token"),
    ],
};

/// Real output (agy 2026-12) uses snake_case (`id`, `remaining_fraction`, `reset_time`);
/// the camelCase names CodexBar documents are accepted too.
pub fn parse(out: &Value) -> Vec<Window> {
    let field = |b: &Value, a: &str, c: &str| b.get(a).or_else(|| b.get(c)).cloned().unwrap_or_default();
    let mut wins = vec![];
    for g in util::get(out, "command.data.groups")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let group = util::get_str(g, "name").unwrap_or("");
        let group = group.trim_end_matches(" models").trim_end_matches(" Models");
        for b in g.get("buckets").and_then(Value::as_array).into_iter().flatten() {
            if b.get("disabled").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            let Some(left) = util::num(&field(b, "remaining_fraction", "remainingFraction")) else {
                continue;
            };
            let id = format!(
                "{} {}",
                field(b, "id", "bucketId").as_str().unwrap_or(""),
                util::get_str(b, "window").unwrap_or("")
            )
            .to_lowercase();
            let (span, secs) = if id.contains("5h") || id.contains("five") {
                ("5h", Some(5 * HOUR))
            } else if id.contains("week") {
                ("Week", Some(WEEK))
            } else {
                ("", None)
            };
            let label = format!("{group} {span}").trim().to_string();
            wins.push(Window::new(
                label,
                (1.0 - left) * 100.0,
                util::epoch(&field(b, "reset_time", "resetTime")),
                secs,
            ));
        }
    }
    wins
}

impl Provider for Agy {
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
        // Every other agent waits for this one. It answers in 2-4 s, so 30 s already means it is stuck.
        let out = D
            .bin()
            .and_then(|b| util::run(&b, &["usage", "--json"], Duration::from_secs(30)).ok());
        let v: Value = out.and_then(|o| serde_json::from_str(&o).ok()).unwrap_or_default();
        let wins = parse(&v);
        Some(if wins.is_empty() {
            Report::new(KIND, NAME, Status::Error).note("`agy usage --json` returned no usage.")
        } else {
            Report::ok(KIND, NAME, None, wins, Source::Cli)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn buckets() {
        let out = json!({"status": "SUCCESS", "command": {"name": "usage", "data": {"groups": [{"name": "Gemini Models", "buckets": [
            {"id": "gemini-5h", "name": "Five Hour Limit Remaining", "window": "5h", "remaining_fraction": 0.75, "reset_time": "2099-01-01T00:00:00Z"},
            {"bucketId": "gemini-weekly", "remainingFraction": 0.4, "resetTime": "2099-01-02T00:00:00Z"},
            {"bucketId": "3p-weekly", "remainingFraction": 1.0, "disabled": true}
        ]}]}}});
        let w = parse(&out);
        assert_eq!(w.len(), 2);
        assert_eq!(
            (w[0].label.as_str(), w[0].percent, w[0].seconds),
            ("Gemini 5h", 25.0, Some(5 * HOUR))
        );
        assert!(w[1].is_week() && (w[1].percent - 60.0).abs() < 1e-9);
    }
}
