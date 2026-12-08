//! Cline CLI. Cline's plan usage-limits API (5-hour, weekly, monthly).
//! Method reference: steipete/CodexBar `Resources/Plugins/clinepass.js`.

use super::{Detect, Login, Provider};
use crate::model::{HOUR, MONTH, Report, Source, Status, WEEK, Window};
use crate::util;
use serde_json::Value;
use std::path::PathBuf;

pub struct Cline;
pub static P: Cline = Cline;
const KIND: &str = "cline";
const NAME: &str = "Cline";
const SETTINGS: &str = ".cline/data/settings/providers.json";

const D: Detect = Detect {
    bins: &["cline"],
    dirs: &[".cline/data"],
    login: &[
        Login::Json(
            SETTINGS,
            &["providers.cline.settings.auth.accessToken", "providers.cline.settings.apiKey"],
        ),
        Login::Env("CLINE_API_KEY"),
    ],
};

fn settings_path() -> PathBuf {
    if let Some(p) = std::env::var_os("CLINE_PROVIDER_SETTINGS_PATH") {
        return PathBuf::from(p);
    }
    util::env_dir("CLINE_DIR", ".cline").join("data/settings/providers.json")
}

fn bearer() -> Option<String> {
    let v = util::read_json(&settings_path()).unwrap_or_default();
    if let Some(t) = util::get_str(&v, "providers.cline.settings.auth.accessToken") {
        let t = if t.starts_with("workos:") {
            t.to_string()
        } else {
            format!("workos:{t}")
        };
        return Some(t);
    }
    util::get_str(&v, "providers.cline.settings.apiKey")
        .map(str::to_string)
        .or_else(|| std::env::var("CLINE_API_KEY").ok())
}

pub fn parse(body: &Value) -> Vec<Window> {
    util::get(body, "data.limits")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|l| {
            let (label, secs) = match util::get_str(l, "type")? {
                "five_hour" => ("5h", 5 * HOUR),
                "weekly" => ("Week", WEEK),
                "monthly" => ("Month", MONTH),
                _ => return None,
            };
            Some(Window::new(
                label,
                util::get_num(l, "percentUsed")?,
                util::get_epoch(l, "resetsAt"),
                Some(secs),
            ))
        })
        .collect()
}

impl Provider for Cline {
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
        let Some(tok) = bearer() else {
            return Some(Report::new(KIND, NAME, Status::LoggedOut));
        };
        let auth = format!("Bearer {tok}");
        let (s, body) = util::http_get(
            "https://api.cline.bot/api/v1/users/me/plan/usage-limits",
            &[("Authorization", &auth)],
        );
        let wins = body.filter(|_| s == 200).map(|b| parse(&b)).unwrap_or_default();
        Some(match (wins.is_empty(), s) {
            (false, _) => Report::ok(KIND, NAME, None, wins, Source::Api),
            (true, 200) => Report::new(KIND, NAME, Status::NoInfo).note("No Cline plan limits on this account."),
            (true, s) => Report::new(KIND, NAME, Status::Error).note(util::http_error("cline", s)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn limits() {
        let body = json!({"success": true, "data": {"limits": [{"type": "five_hour", "percentUsed": 12, "resetsAt": null}, {"type": "weekly", "percentUsed": 40.5, "resetsAt": "2099-01-01T00:00:00Z"}]}});
        let w = parse(&body);
        assert_eq!(w.len(), 2);
        assert!(w[1].is_week() && w[1].percent == 40.5);
    }
}
