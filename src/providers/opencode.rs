//! OpenCode. A front end over many providers; only the OpenCode Go subscription has limits
//! (rolling 5h, weekly, monthly). Method reference: levi-qiao/herdr-agent-usage
//! `src/providers/opencode_go.rs`.

use super::{Detect, Login, Provider};
use crate::model::{HOUR, MONTH, Report, Source, Status, WEEK, Window};
use crate::util;
use serde_json::Value;
use std::path::PathBuf;

pub struct OpenCode;
pub static P: OpenCode = OpenCode;
const KIND: &str = "opencode";
const NAME: &str = "OpenCode";

const D: Detect = Detect {
    bins: &["opencode"],
    dirs: &[".local/share/opencode"],
    login: &[Login::File(".local/share/opencode/auth.json")],
};

fn auth_path() -> PathBuf {
    if let Some(d) = std::env::var_os("OPENCODE_DATA_DIR") {
        return PathBuf::from(d).join("auth.json");
    }
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| util::home_path(".local/share"))
        .join("opencode/auth.json")
}

pub fn parse(body: &Value) -> Vec<Window> {
    [("rolling", "5h", 5 * HOUR), ("weekly", "Week", WEEK), ("monthly", "Month", MONTH)]
        .iter()
        .filter_map(|(k, label, secs)| {
            let w = util::get(body, &format!("usage.{k}"))?;
            let pct = ["percent", "usagePercent", "usedPercent"]
                .iter()
                .find_map(|f| util::get_num(w, f))?;
            let reset = util::get_num(w, "resetInSec").map(|s| util::now() + s as i64);
            Some(Window::new(*label, pct, reset, Some(*secs)))
        })
        .collect()
}

impl Provider for OpenCode {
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
        let auth = util::read_json(&auth_path()).unwrap_or_default();
        let Some(key) = util::get_str(&auth, "opencode-go.key") else {
            return Some(
                Report::new(KIND, NAME, Status::NoInfo).note("Limits belong to the model provider; only OpenCode Go has its own."),
            );
        };
        let bearer = format!("Bearer {key}");
        let (s, body) = util::http_get("https://opencode.ai/zen/go/v1/usage", &[("Authorization", &bearer)]);
        let wins = body.filter(|_| s == 200).map(|b| parse(&b)).unwrap_or_default();
        Some(if wins.is_empty() {
            Report::new(KIND, NAME, Status::Error).note(util::http_error("opencode", s))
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
    fn go_usage() {
        let w = parse(&json!({"usage": {"rolling": {"percent": 10, "resetInSec": 3600}, "weekly": {"usedPercent": 42}}}));
        assert_eq!(w.len(), 2);
        assert!(w[1].is_week() && w[1].percent == 42.0);
        assert!(w[0].resets_at.unwrap() > util::now());
    }
}
