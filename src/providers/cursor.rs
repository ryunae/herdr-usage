//! Cursor CLI (`cursor-agent`). The usage call the CLI itself makes:
//! POST api2.cursor.sh/aiserver.v1.DashboardService/GetCurrentPeriodUsage. The window is the
//! billing cycle, named from its length (a week on some plans, a month on others).
//! Method reference: levi-qiao/herdr-agent-usage `src/providers/cursor.rs`.

use super::{Detect, Login, Provider};
use crate::model::{MONTH, Report, Source, Status, Window, label_for};
use crate::util;
use serde_json::{Value, json};

pub struct Cursor;
pub static P: Cursor = Cursor;
const KIND: &str = "cursor";
const NAME: &str = "Cursor";

const D: Detect = Detect {
    bins: &["cursor-agent"],
    dirs: &[],
    login: &[
        Login::Keychain("cursor-access-token"),
        Login::Json(".cursor/cli-config.json", &["authInfo.authId", "authInfo.userId"]),
        Login::Json(".cursor/auth.json", &["accessToken"]),
    ],
};

pub const USAGE_URL: &str = "https://api2.cursor.sh/aiserver.v1.DashboardService/GetCurrentPeriodUsage";

pub fn parse(body: &Value) -> Vec<Window> {
    let reset = util::get_epoch(body, "billingCycleEnd");
    let secs = reset
        .zip(util::get_epoch(body, "billingCycleStart"))
        .map_or(MONTH, |(end, start)| end - start);
    let name = label_for(secs);
    [("planUsage.totalPercentUsed", ""), ("planUsage.apiPercentUsed", " (API)")]
        .iter()
        .filter_map(|(p, tag)| Some(Window::new(format!("{name}{tag}"), util::get_num(body, p)?, reset, Some(secs))))
        .collect()
}

fn token() -> Option<String> {
    util::keychain("cursor-access-token", Some("cursor-user")).or_else(|| {
        util::read_json(&util::home_path(".cursor/auth.json")).and_then(|v| util::get_str(&v, "accessToken").map(str::to_string))
    })
}

impl Provider for Cursor {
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
        let acct = util::read_json(&util::home_path(".cursor/cli-config.json"))
            .and_then(|v| util::get_str(&v, "authInfo.email").map(str::to_string));
        if super::grok::on_cursor_plan() {
            return Some(
                Report::new(KIND, NAME, Status::NoInfo)
                    .account(acct)
                    .note("Same plan as Grok Build; its usage shows on the Grok row."),
            );
        }
        let Some(tok) = token() else {
            return Some(
                Report::new(KIND, NAME, Status::NoInfo)
                    .account(acct)
                    .note("Login token not readable."),
            );
        };
        let bearer = format!("Bearer {tok}");
        let (s, body) = util::http_post(
            USAGE_URL,
            &[("Authorization", &bearer), ("Connect-Protocol-Version", "1")],
            &json!({}),
        );
        let wins = body.filter(|_| s == 200).map(|b| parse(&b)).unwrap_or_default();
        Some(if wins.is_empty() {
            Report::new(KIND, NAME, Status::Error)
                .account(acct)
                .note(util::http_error("cursor-agent", s))
        } else {
            Report::ok(KIND, NAME, acct, wins, Source::Api)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_usage() {
        let end = (util::now() + 86_400) * 1000;
        let body = json!({"billingCycleEnd": end.to_string(), "planUsage": {"totalPercentUsed": 55.6, "autoPercentUsed": 55.6}});
        let w = parse(&body);
        assert_eq!(w.len(), 1);
        assert_eq!(
            (w[0].label.as_str(), w[0].percent, w[0].resets_at),
            ("Month", 55.6, Some(end / 1000))
        );
        // A 7-day billing cycle is a weekly window.
        let start = end - 7 * 86_400 * 1000;
        let body =
            json!({"billingCycleStart": start.to_string(), "billingCycleEnd": end.to_string(), "planUsage": {"totalPercentUsed": 88.6}});
        assert_eq!(parse(&body)[0].label, "Week");
    }
}
