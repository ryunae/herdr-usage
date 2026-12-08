//! Codex. Order: chatgpt.com/backend-api/wham/usage (`$CODEX_HOME/auth.json`) -> newest rollout
//! `rate_limits`. Windows are told apart by length, not slot: some plans put the weekly
//! window in `primary`.

use super::Provider;
use crate::model::{Report, Source, Status, Window, label_for};
use crate::util;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub struct Codex;
pub static P: Codex = Codex;
const KIND: &str = "codex";
const NAME: &str = "Codex";

fn home() -> PathBuf {
    util::env_dir("CODEX_HOME", ".codex")
}

fn window(secs: Option<f64>, pct: Option<f64>, reset: Option<i64>) -> Option<Window> {
    let secs = secs? as i64;
    Some(Window::new(label_for(secs), pct?, reset, Some(secs)))
}

pub fn parse_api(body: &Value) -> Vec<Window> {
    ["rate_limit.primary_window", "rate_limit.secondary_window"]
        .iter()
        .filter_map(|p| util::get(body, p).filter(|w| w.is_object()))
        .filter_map(|w| {
            window(
                util::get_num(w, "limit_window_seconds"),
                util::get_num(w, "used_percent"),
                util::get_epoch(w, "reset_at"),
            )
        })
        .collect()
}

pub fn parse_rate_limits(rl: &Value) -> Vec<Window> {
    ["primary", "secondary"]
        .iter()
        .filter_map(|p| rl.get(*p).filter(|w| w.is_object()))
        .filter_map(|w| {
            window(
                util::get_num(w, "window_minutes").map(|m| m * 60.0),
                util::get_num(w, "used_percent"),
                util::get_epoch(w, "resets_at"),
            )
        })
        .collect()
}

pub fn local(dir: &Path, acct: Option<String>) -> Option<Report> {
    let mut files = vec![];
    util::walk(
        &dir.join("sessions"),
        &|n| n.starts_with("rollout-") && n.ends_with(".jsonl"),
        &mut files,
    );
    files.sort_by_key(|p| std::cmp::Reverse(util::mtime(p)));
    for p in files.iter().take(20) {
        for line in util::tail_lines(p, 512 * 1024).iter().rev() {
            if !line.contains("\"rate_limits\"") {
                continue;
            }
            let Ok(ev) = serde_json::from_str::<Value>(line) else { continue };
            let wins = util::get(&ev, "payload.rate_limits").map(parse_rate_limits).unwrap_or_default();
            if !wins.is_empty() {
                let observed = util::get_epoch(&ev, "timestamp").unwrap_or_else(|| util::mtime(p));
                return Some(Report::ok(KIND, NAME, acct, wins, Source::Local).observed(Some(observed)));
            }
        }
    }
    None
}

impl Provider for Codex {
    fn kind(&self) -> &'static str {
        KIND
    }
    fn name(&self) -> &'static str {
        NAME
    }
    fn fetch(&self) -> Option<Report> {
        let dir = home();
        let auth = util::read_json(&dir.join("auth.json")).unwrap_or(Value::Null);
        let Some(access) = util::get_str(&auth, "tokens.access_token") else {
            if util::has(&auth, "OPENAI_API_KEY") {
                return Some(Report::new(KIND, NAME, Status::NoInfo).note("API key (pay as you go): no plan limits."));
            }
            return (util::which(&["codex"]).is_some() || dir.exists()).then(|| Report::new(KIND, NAME, Status::LoggedOut));
        };
        let acct = util::get_str(&auth, "tokens.id_token").and_then(|t| util::jwt_claims(t)["email"].as_str().map(str::to_string));
        let bearer = format!("Bearer {access}");
        let account_id = util::get_str(&auth, "tokens.account_id").unwrap_or("");
        let (s, body) = util::http_get(
            "https://chatgpt.com/backend-api/wham/usage",
            &[("Authorization", &bearer), ("ChatGPT-Account-Id", account_id)],
        );
        let wins = body.filter(|_| s == 200).map(|b| parse_api(&b)).unwrap_or_default();
        if !wins.is_empty() {
            return Some(Report::ok(KIND, NAME, acct, wins, Source::Api));
        }
        local(&dir, acct.clone()).or_else(|| {
            Some(
                Report::new(KIND, NAME, Status::Error)
                    .account(acct)
                    .note(util::http_error("codex", s)),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn api_weekly_in_primary_slot() {
        let future = util::now() + 86_400;
        let body = json!({"rate_limit": {"primary_window": {"used_percent": 15, "limit_window_seconds": 604800, "reset_at": future}, "secondary_window": null}});
        let w = parse_api(&body);
        assert_eq!((w[0].label.as_str(), w[0].percent, w[0].resets_at), ("Week", 15.0, Some(future)));
        assert_eq!(w.len(), 1);
    }

    #[test]
    fn rollout_two_windows() {
        let rl =
            json!({"primary": {"used_percent": 40, "window_minutes": 300}, "secondary": {"used_percent": 22, "window_minutes": 10080}});
        let labels: Vec<_> = parse_rate_limits(&rl).into_iter().map(|w| w.label).collect();
        assert_eq!(labels, ["5h", "Week"]);
    }

    #[test]
    fn local_reads_latest_rollout() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path().join("sessions/2030/01/01");
        std::fs::create_dir_all(&d).unwrap();
        let ev = json!({"timestamp": "2030-01-01T00:00:00Z", "payload": {"type": "token_count",
            "rate_limits": {"primary": {"used_percent": 9, "window_minutes": 10080, "resets_at": util::now() + 999}}}});
        std::fs::write(d.join("rollout-x.jsonl"), format!("{{}}\n{ev}\n")).unwrap();
        let r = local(tmp.path(), None).unwrap();
        assert_eq!((r.windows[0].percent, r.source), (9.0, Some(Source::Local)));
    }
}
