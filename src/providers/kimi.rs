//! Kimi Code CLI. Unofficial `coding/v1/usages` (weekly + 5-hour) with the CLI's access token.
//! The token lives ~15 minutes and only the CLI refreshes it; when expired we say so.
//! Method reference: steipete/CodexBar `Providers/Kimi/`.

use super::{Detect, Login, Provider};
use crate::model::{DAY, HOUR, Report, Source, Status, WEEK, Window, label_for};
use crate::util;
use serde_json::Value;
use std::path::PathBuf;

pub struct Kimi;
pub static P: Kimi = Kimi;
const KIND: &str = "kimi";
const NAME: &str = "Kimi Code";

const D: Detect = Detect {
    bins: &["kimi"],
    dirs: &[".kimi-code"],
    login: &[Login::File(".kimi-code/credentials"), Login::Env("KIMI_CODE_API_KEY")],
};

fn creds() -> Option<Value> {
    let dir: PathBuf = util::env_dir("KIMI_CODE_HOME", ".kimi-code").join("credentials");
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    files
        .iter()
        .filter_map(|p| util::read_json(p))
        .find(|v| util::has(v, "access_token"))
}

fn pct(d: &Value) -> Option<f64> {
    let limit = util::get_num(d, "limit").filter(|l| *l > 0.0)?;
    let used = util::get_num(d, "used").or_else(|| Some(limit - util::get_num(d, "remaining")?))?;
    Some(used / limit * 100.0)
}

fn reset(d: &Value) -> Option<i64> {
    util::get_epoch(d, "resetTime").or_else(|| util::get_epoch(d, "reset_at"))
}

pub fn parse(body: &Value) -> Vec<Window> {
    let mut wins = vec![];
    if let Some(u) = body.get("usage").filter(|u| u.is_object())
        && let Some(p) = pct(u)
    {
        wins.push(Window::new("Week", p, reset(u), Some(WEEK)));
    }
    for l in body.get("limits").and_then(Value::as_array).into_iter().flatten() {
        let (Some(d), Some(n)) = (l.get("detail"), util::get_num(l, "window.duration")) else {
            continue;
        };
        let unit = util::get_str(l, "window.timeUnit").unwrap_or("").to_uppercase();
        let secs = (n * if unit.contains("MINUTE") {
            60.0
        } else if unit.contains("HOUR") {
            HOUR as f64
        } else if unit.contains("DAY") {
            DAY as f64
        } else {
            1.0
        }) as i64;
        if let Some(p) = pct(d) {
            wins.push(Window::new(label_for(secs), p, reset(d), Some(secs)));
        }
    }
    wins
}

impl Provider for Kimi {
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
        let Some(c) = creds() else {
            return Some(Report::new(KIND, NAME, Status::NoInfo).note("API key: no plan limits."));
        };
        if util::get_epoch(&c, "expires_at").is_some_and(|e| e < util::now()) {
            return Some(Report::new(KIND, NAME, Status::NoInfo).note("Login token expired. Run `kimi` once to refresh it."));
        }
        let bearer = format!("Bearer {}", util::get_str(&c, "access_token").unwrap_or_default());
        let (s, body) = util::http_get(
            "https://api.kimi.com/coding/v1/usages",
            &[("Authorization", &bearer), ("X-Msh-Platform", "kimi_code_cli")],
        );
        let wins = body.filter(|_| s == 200).map(|b| parse(&b)).unwrap_or_default();
        Some(if wins.is_empty() {
            Report::new(KIND, NAME, Status::Error).note(util::http_error("kimi", s))
        } else {
            Report::ok(KIND, NAME, None, wins, Source::Api)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn weekly_and_5h() {
        let body = json!({"usage": {"limit": 100, "used": 25, "resetTime": "2099-01-01T00:00:00Z"},
            "limits": [{"window": {"duration": 300, "timeUnit": "TIME_UNIT_MINUTE"}, "detail": {"limit": 50, "remaining": 40}}]});
        let w = parse(&body);
        assert_eq!(w.len(), 2);
        assert!(w[0].is_week() && w[0].percent == 25.0);
        assert_eq!((w[1].label.as_str(), w[1].percent), ("5h", 20.0));
    }
}
