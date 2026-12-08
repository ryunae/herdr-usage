//! Factory Droid. The CLI's session files are encrypted and never read; limits are shown only
//! when FACTORY_API_KEY is set. Method reference: steipete/CodexBar `Providers/Factory/`.

use super::{Detect, Login, Provider};
use crate::model::{HOUR, MONTH, Report, Source, Status, WEEK, Window};
use crate::util;
use serde_json::Value;

pub struct Droid;
pub static P: Droid = Droid;
const KIND: &str = "droid";
const NAME: &str = "Factory Droid";

const D: Detect = Detect {
    bins: &["droid"],
    dirs: &[".factory"],
    login: &[
        Login::File(".factory/auth.v2.file"),
        Login::File(".factory/auth.v2.key"),
        Login::File(".factory/auth.encrypted"),
        Login::Env("FACTORY_API_KEY"),
    ],
};

pub fn parse(body: &Value) -> Vec<Window> {
    [("fiveHour", "5h", 5 * HOUR), ("weekly", "Week", WEEK), ("monthly", "Month", MONTH)]
        .iter()
        .filter_map(|(k, label, secs)| {
            let w = util::get(body, &format!("limits.standard.{k}"))?;
            let reset = util::get_epoch(w, "windowEnd").or_else(|| util::get_num(w, "secondsRemaining").map(|s| util::now() + s as i64));
            Some(Window::new(*label, util::get_num(w, "usedPercent")?, reset, Some(*secs)))
        })
        .collect()
}

impl Provider for Droid {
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
        let Some(key) = std::env::var("FACTORY_API_KEY").ok().filter(|k| !k.is_empty()) else {
            return Some(Report::new(KIND, NAME, Status::NoInfo).note("Set FACTORY_API_KEY to show limits."));
        };
        let bearer = format!("Bearer {key}");
        let (s, body) = util::http_get(
            "https://api.factory.ai/api/billing/limits",
            &[
                ("Authorization", &bearer),
                ("x-factory-client", "web-app"),
                ("Origin", "https://app.factory.ai"),
            ],
        );
        let wins = body.filter(|_| s == 200).map(|b| parse(&b)).unwrap_or_default();
        Some(if wins.is_empty() {
            Report::new(KIND, NAME, Status::Error).note(util::http_error("droid", s))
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
    fn standard_limits() {
        let w = parse(
            &json!({"limits": {"standard": {"fiveHour": {"usedPercent": 5}, "weekly": {"usedPercent": 33, "windowEnd": "2099-01-01T00:00:00Z"}}}}),
        );
        assert_eq!(w.len(), 2);
        assert!(w[1].is_week() && w[1].percent == 33.0);
    }
}
