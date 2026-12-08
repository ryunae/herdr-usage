//! Kilo Code CLI. Monthly Kilo Pass credits from Kilo's tRPC API (OAuth access token).
//! Method reference: levi-qiao/herdr-agent-usage `src/providers/kilo.rs`.

use super::{Detect, Login, Provider};
use crate::model::{MONTH, Report, Source, Status, Window};
use crate::util;
use serde_json::Value;
use std::path::PathBuf;

pub struct Kilo;
pub static P: Kilo = Kilo;
const KIND: &str = "kilo";
const NAME: &str = "Kilo Code";
const URL: &str = "https://api.kilo.ai/api/trpc/kiloPass.getState?batch=1&input=%7B%220%22%3Anull%7D";

const D: Detect = Detect {
    bins: &["kilo"],
    dirs: &[".local/share/kilo"],
    login: &[
        Login::Json(".local/share/kilo/auth.json", &["kilo.access"]),
        Login::Env("KILO_API_KEY"),
    ],
};

fn auth_path() -> PathBuf {
    if let Some(d) = std::env::var_os("KILO_DATA_DIR") {
        return PathBuf::from(d).join("auth.json");
    }
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| util::home_path(".local/share"))
        .join("kilo/auth.json")
}

/// Some(windows) when there is an active subscription, None when credits only.
pub fn parse(body: &Value) -> Option<Vec<Window>> {
    let sub = util::get(body, "0.result.data.json.subscription").filter(|s| s.is_object())?;
    if !matches!(util::get_str(sub, "status"), Some("active" | "past_due" | "trialing")) {
        return None;
    }
    let total = util::get_num(sub, "currentPeriodBaseCreditsUsd").unwrap_or(0.0)
        + util::get_num(sub, "currentPeriodBonusCreditsUsd").unwrap_or(0.0);
    let used = util::get_num(sub, "currentPeriodUsageUsd")?;
    let reset = util::get_epoch(sub, "nextBillingAt").or_else(|| util::get_epoch(sub, "nextRenewalAt"));
    Some(if total > 0.0 {
        vec![Window::new("Month", used / total * 100.0, reset, Some(MONTH))]
    } else {
        vec![]
    })
}

impl Provider for Kilo {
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
        let tok = util::get_str(&auth, "kilo.access")
            .map(str::to_string)
            .or_else(|| std::env::var("KILO_API_KEY").ok())?;
        let bearer = format!("Bearer {tok}");
        let (s, body) = util::http_get(URL, &[("Authorization", &bearer)]);
        Some(match body.filter(|_| s == 200).map(|b| parse(&b)) {
            Some(Some(w)) if !w.is_empty() => Report::ok(KIND, NAME, None, w, Source::Api),
            Some(_) => Report::new(KIND, NAME, Status::NoInfo).note("No Kilo Pass subscription; credits only."),
            None => Report::new(KIND, NAME, Status::Error).note(util::http_error("kilo", s)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn kilo_pass() {
        let body = json!([{"result": {"data": {"json": {"subscription": {"status": "active", "currentPeriodUsageUsd": 5.0,
            "currentPeriodBaseCreditsUsd": 15.0, "currentPeriodBonusCreditsUsd": 5.0, "nextBillingAt": "2099-01-01T00:00:00Z"}}}}}]);
        assert_eq!(parse(&body).unwrap()[0].percent, 25.0);
        assert!(parse(&json!([{"result": {"data": {"json": {"subscription": null}}}}])).is_none());
    }
}
