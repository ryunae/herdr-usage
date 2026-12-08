//! Meta Muse Code. The call the CLI itself makes (POST api.meta.ai/muse-code/key) carries
//! `subs_usage` (5-hour + weekly). The response also holds an API key and billing details:
//! only `subs_usage` and `is_subs_active` are read, the rest is dropped at once. A token kept
//! in the Keychain is not read (macOS would prompt). Method reference:
//! levi-qiao/herdr-agent-usage `src/providers/muse.rs`.

use super::{Detect, Provider};
use crate::model::{Report, Source, Status, WEEK, Window, label_for};
use crate::util;
use serde_json::{Value, json};
use std::path::PathBuf;

pub struct Muse;
pub static P: Muse = Muse;
const KIND: &str = "muse";
const NAME: &str = "Muse Code";

const D: Detect = Detect {
    bins: &["muse", "muse-code"],
    dirs: &[".config/muse/auth.json"],
    login: &[],
};

fn auth_path() -> PathBuf {
    if let Some(p) = std::env::var_os("MUSE_AUTH_PATH") {
        return PathBuf::from(p);
    }
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| util::home_path(".config"))
        .join("muse/auth.json")
}

pub fn parse(body: &Value) -> Option<Vec<Window>> {
    if body.get("is_subs_active").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    let mut wins = vec![];
    if let Some(w) = util::get(body, "subs_usage.window") {
        let secs = util::get_num(w, "window_duration_mins")
            .map(|m| (m * 60.0) as i64)
            .unwrap_or(5 * 3600);
        if let Some(p) = util::get_num(w, "used_percent") {
            wins.push(Window::new(label_for(secs), p, util::get_epoch(w, "resets_at"), Some(secs)));
        }
    }
    if let Some(w) = util::get(body, "subs_usage.weekly")
        && let Some(p) = util::get_num(w, "used_percent")
    {
        wins.push(Window::new("Week", p, util::get_epoch(w, "resets_at"), Some(WEEK)));
    }
    Some(wins)
}

impl Provider for Muse {
    fn kind(&self) -> &'static str {
        KIND
    }
    fn name(&self) -> &'static str {
        NAME
    }
    fn fetch(&self) -> Option<Report> {
        if !D.installed() {
            return None;
        }
        let auth = util::read_json(&auth_path()).unwrap_or_default();
        let meta = util::get(&auth, "providers.meta").cloned().unwrap_or_default();
        let oauth = util::get_str(&meta, "mechanism") == Some("oauth");
        if !oauth && !util::has(&meta, "api_key") {
            return Some(Report::new(KIND, NAME, Status::LoggedOut));
        }
        let Some(tok) = util::get_str(&meta, "access_token") else {
            let note = if util::get_str(&meta, "storage") == Some("keychain") {
                "Token is in the Keychain; not read to avoid a permission prompt."
            } else {
                "API key: no plan limits."
            };
            return Some(Report::new(KIND, NAME, Status::NoInfo).note(note));
        };
        let bearer = format!("Bearer {tok}");
        let (s, body) = util::http_post(
            "https://api.meta.ai/muse-code/key",
            &[("Authorization", &bearer), ("x-api-version", "1.0.0")],
            &json!({}),
        );
        let parsed = body.filter(|_| s == 200).map(|b| parse(&b)); // `b` (with the key) is dropped here
        Some(match parsed {
            Some(Some(w)) if !w.is_empty() => Report::ok(KIND, NAME, None, w, Source::Api),
            Some(_) => Report::new(KIND, NAME, Status::NoInfo).note("No active subscription window."),
            None => Report::new(KIND, NAME, Status::Error).note(util::http_error("muse", s)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subs_usage() {
        let body = json!({"is_subs_active": true, "subs_usage": {"window": {"used_percent": 10, "window_duration_mins": 300, "resets_at": 4070908800i64}, "weekly": {"used_percent": 70, "resets_at": "4071513600"}}});
        let w = parse(&body).unwrap();
        assert_eq!((w[0].label.as_str(), w[1].label.as_str(), w[1].percent), ("5h", "Week", 70.0));
        assert!(parse(&json!({"is_subs_active": false})).is_none());
    }
}
