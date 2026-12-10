//! Grok Build. Order: cli-chat-proxy.grok.com/v1/billing (`~/.grok/auth.json` key) ->
//! the billing record Grok itself writes to `~/.grok/logs/unified.jsonl`.
//! When Grok is signed in through Cursor it runs on the Cursor plan, and that plan's usage is read.

use super::Provider;
use crate::model::{DAY, MONTH, Report, Source, Status, WEEK, Window};
use crate::util;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub struct Grok;
pub static P: Grok = Grok;
const KIND: &str = "grok";
const NAME: &str = "Grok";

fn home() -> PathBuf {
    util::env_dir("GROK_HOME", ".grok")
}

pub fn parse_config(cfg: &Value) -> Vec<Window> {
    let Some(pct) = util::get_num(cfg, "creditUsagePercent") else {
        return vec![];
    };
    let reset = util::get_epoch(cfg, "currentPeriod.end").or_else(|| util::get_epoch(cfg, "billingPeriodEnd"));
    let (label, secs) = match util::get_str(cfg, "currentPeriod.type") {
        Some("USAGE_PERIOD_TYPE_WEEKLY") => ("Week", Some(WEEK)),
        Some("USAGE_PERIOD_TYPE_MONTHLY") => ("Month", Some(MONTH)),
        Some("USAGE_PERIOD_TYPE_DAILY") => ("Day", Some(DAY)),
        _ => ("Credits", None),
    };
    vec![Window::new(label, pct, reset, secs)]
}

pub fn local(dir: &Path, acct: Option<String>) -> Option<Report> {
    util::tail_lines(&dir.join("logs/unified.jsonl"), 4 * 1024 * 1024)
        .iter()
        .rev()
        .find_map(|line| {
            if !line.contains("creditUsagePercent") {
                return None;
            }
            let ev: Value = serde_json::from_str(line).ok()?;
            let wins = parse_config(util::get(&ev, "ctx.config")?);
            (!wins.is_empty()).then(|| Report::ok(KIND, NAME, acct.clone(), wins, Source::Local).observed(util::get_epoch(&ev, "ts")))
        })
}

/// The login Grok uses: the entry of `auth.json` that expires last.
fn login(auth: &Value) -> Option<&Value> {
    auth.as_object()
        .into_iter()
        .flat_map(|m| m.values())
        .filter(|v| util::has(v, "key"))
        .max_by_key(|v| v.get("expires_at").and_then(Value::as_str).unwrap_or("").to_string())
}

fn via_cursor(entry: &Value) -> bool {
    util::get_str(entry, "oidc_issuer") == Some("https://cursor.com")
}

/// Grok Build is signed in through Cursor: both CLIs then run on one plan, shown on the Grok row.
pub fn on_cursor_plan() -> bool {
    util::read_json(&home().join("auth.json")).is_some_and(|a| login(&a).is_some_and(via_cursor))
}

impl Provider for Grok {
    fn kind(&self) -> &'static str {
        KIND
    }
    fn name(&self) -> &'static str {
        NAME
    }
    fn fetch(&self) -> Option<Report> {
        let dir = home();
        let auth = util::read_json(&dir.join("auth.json")).unwrap_or(Value::Null);
        let Some(entry) = login(&auth) else {
            return (util::which(&["grok"]).is_some() || dir.exists()).then(|| Report::new(KIND, NAME, Status::LoggedOut));
        };
        let acct = util::get_str(entry, "email").map(str::to_string);
        // expires_at is not used to skip the call: keys were observed to keep working past it.
        let bearer = format!("Bearer {}", util::get_str(entry, "key").unwrap_or_default());
        if via_cursor(entry) {
            let (s, body) = util::http_post(
                super::cursor::USAGE_URL,
                &[("Authorization", &bearer), ("Connect-Protocol-Version", "1")],
                &serde_json::json!({}),
            );
            let wins = body.filter(|_| s == 200).map(|b| super::cursor::parse(&b)).unwrap_or_default();
            if !wins.is_empty() {
                return Some(
                    Report::ok(KIND, NAME, acct, wins, Source::Api).note("Signed in through Cursor: this is the Cursor plan's usage."),
                );
            }
        }
        let (s, body) = util::http_get(
            "https://cli-chat-proxy.grok.com/v1/billing?format=credits",
            &[("Authorization", &bearer), ("x-xai-token-auth", "xai-grok-cli")],
        );
        let wins = body
            .filter(|_| s == 200)
            .and_then(|b| b.get("config").map(parse_config))
            .unwrap_or_default();
        if !wins.is_empty() {
            return Some(Report::ok(KIND, NAME, acct, wins, Source::Api));
        }
        local(&dir, acct.clone()).or_else(|| {
            Some(
                Report::new(KIND, NAME, Status::Error)
                    .account(acct)
                    .note(util::http_error("grok", s)),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn login_picks_latest_and_knows_cursor() {
        let auth = json!({
            "https://auth.x.ai::id": {"key": "a", "expires_at": "2026-12-08T00:00:00Z", "oidc_issuer": "https://auth.x.ai"},
            "cursor::session": {"key": "b", "expires_at": "2027-02-06T00:00:00Z", "oidc_issuer": "https://cursor.com"},
        });
        assert!(via_cursor(login(&auth).unwrap()));
        let xai = json!({"x": {"key": "a", "expires_at": "2027-01-01T00:00:00Z", "oidc_issuer": "https://auth.x.ai"}});
        assert!(!via_cursor(login(&xai).unwrap()));
    }

    #[test]
    fn period_labels() {
        let mut cfg =
            json!({"creditUsagePercent": 55.0, "currentPeriod": {"type": "USAGE_PERIOD_TYPE_WEEKLY", "end": "2099-01-01T00:00:00+00:00"}});
        assert_eq!(parse_config(&cfg)[0].label, "Week");
        cfg["currentPeriod"]["type"] = json!("USAGE_PERIOD_TYPE_MONTHLY");
        assert_eq!(parse_config(&cfg)[0].label, "Month");
    }

    #[test]
    fn local_billing_log() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("logs")).unwrap();
        let line = json!({"ts": "2030-01-01T00:00:00Z", "ctx": {"config": {"creditUsagePercent": 12.5,
            "currentPeriod": {"type": "USAGE_PERIOD_TYPE_WEEKLY", "end": "2099-01-01T00:00:00Z"}}}});
        std::fs::write(tmp.path().join("logs/unified.jsonl"), format!("{{\"msg\":\"other\"}}\n{line}\n")).unwrap();
        let r = local(tmp.path(), None).unwrap();
        assert_eq!((r.windows[0].percent, r.source), (12.5, Some(Source::Local)));
    }
}
