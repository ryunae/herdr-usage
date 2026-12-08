//! Devin CLI. The Connect RPC the CLI uses: SeatManagementService/GetUserStatus with the
//! long-lived `windsurf_api_key`. Daily and weekly quotas (reported as % remaining).
//! Method reference: levi-qiao/herdr-agent-usage `src/providers/devin.rs`.

use super::{Detect, Login, Provider};
use crate::model::{DAY, Report, Source, Status, WEEK, Window};
use crate::util;
use serde_json::{Value, json};
use std::path::PathBuf;

pub struct Devin;
pub static P: Devin = Devin;
const KIND: &str = "devin";
const NAME: &str = "Devin";

const D: Detect = Detect {
    bins: &["devin"],
    dirs: &[".local/share/devin"],
    login: &[Login::File(".local/share/devin/credentials.toml")],
};

fn creds_path() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| util::home_path(".local/share"))
        .join("devin/credentials.toml")
}

pub fn parse(body: &Value) -> Vec<Window> {
    let ps = util::get(body, "userStatus.planStatus").cloned().unwrap_or_default();
    [("daily", "Day", DAY), ("weekly", "Week", WEEK)]
        .iter()
        .filter_map(|(k, label, secs)| {
            let left = util::get_num(&ps, &format!("{k}QuotaRemainingPercent"))?;
            Some(Window::new(
                *label,
                100.0 - left,
                util::get_epoch(&ps, &format!("{k}QuotaResetAtUnix")),
                Some(*secs),
            ))
        })
        .collect()
}

impl Provider for Devin {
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
        let creds: Option<toml::Table> = std::fs::read_to_string(creds_path()).ok().and_then(|s| s.parse().ok());
        let key = creds.as_ref().and_then(|c| c.get("windsurf_api_key")?.as_str().map(str::to_string));
        let Some(key) = key.filter(|k| !k.is_empty()) else {
            return Some(Report::new(KIND, NAME, Status::LoggedOut));
        };
        let server = creds
            .as_ref()
            .and_then(|c| c.get("api_server_url")?.as_str().map(str::to_string))
            .unwrap_or_else(|| "https://server.codeium.com".into());
        let meta = json!({"metadata": {"apiKey": key, "ideName": "devin", "ideVersion": "0.0.0", "extensionName": "devin", "extensionVersion": "0.0.0", "locale": "en"}});
        let (s, body) = util::http_post(
            &format!(
                "{}/exa.seat_management_pb.SeatManagementService/GetUserStatus",
                server.trim_end_matches('/')
            ),
            &[],
            &meta,
        );
        let wins = body.filter(|_| s == 200).map(|b| parse(&b)).unwrap_or_default();
        Some(if wins.is_empty() {
            Report::new(KIND, NAME, Status::Error).note(util::http_error("devin", s))
        } else {
            Report::ok(KIND, NAME, None, wins, Source::Api)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotas() {
        let body = json!({"userStatus": {"planStatus": {"dailyQuotaRemainingPercent": 70, "dailyQuotaResetAtUnix": "4070908800",
            "weeklyQuotaRemainingPercent": 45, "weeklyQuotaResetAtUnix": "4071513600"}}});
        let w = parse(&body);
        assert_eq!((w[0].percent, w[1].percent), (30.0, 55.0));
        assert_eq!(w[1].resets_at, Some(4_071_513_600));
    }
}
