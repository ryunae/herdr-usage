//! Kiro CLI. Monthly credits from CodeWhisperer GetUsageLimits, with the access token Kiro
//! keeps in its SQLite state DB (opened read-only).
//! Method reference: steipete/CodexBar `Providers/Kiro/KiroUsageLimitsAPI.swift`.

use super::{Detect, Login, Provider};
use crate::model::{MONTH, Report, Source, Status, Window};
use crate::util;
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde_json::{Value, json};
use std::path::PathBuf;

pub struct Kiro;
pub static P: Kiro = Kiro;
const KIND: &str = "kiro";
const NAME: &str = "Kiro";

const D: Detect = Detect {
    bins: &["kiro-cli"],
    dirs: &["Library/Application Support/kiro-cli", ".local/share/kiro-cli"],
    login: &[
        Login::File("Library/Application Support/kiro-cli/data.sqlite3"),
        Login::File(".local/share/kiro-cli/data.sqlite3"),
    ],
};

fn db_path() -> PathBuf {
    if let Some(d) = std::env::var_os("KIRO_DATA_DIR") {
        return PathBuf::from(d).join("data.sqlite3");
    }
    let mac = util::home_path("Library/Application Support/kiro-cli/data.sqlite3");
    if mac.exists() {
        mac
    } else {
        util::home_path(".local/share/kiro-cli/data.sqlite3")
    }
}

/// (access token, profile ARN) from the state DB.
fn read_db() -> Option<(String, Option<String>)> {
    let c = Connection::open_with_flags(db_path(), OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).ok()?;
    let val = |table: &str, key: &str| -> Option<Value> {
        let s: String = c
            .query_row(&format!("SELECT value FROM {table} WHERE key = ?1"), [key], |r| r.get(0))
            .optional()
            .ok()??;
        serde_json::from_str(&s).ok()
    };
    let tok = ["kirocli:odic:token", "kirocli:social:token"]
        .iter()
        .find_map(|k| val("auth_kv", k).and_then(|v| util::get_str(&v, "access_token").map(str::to_string)))?;
    let arn = val("state", "api.codewhisperer.profile").and_then(|v| util::get_str(&v, "arn").map(str::to_string));
    Some((tok, arn))
}

pub fn parse(body: &Value) -> Vec<Window> {
    body.get("usageBreakdownList")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|b| util::get_str(b, "resourceType") == Some("CREDIT"))
        .filter_map(|b| {
            let limit = util::get_num(b, "usageLimitWithPrecision").filter(|l| *l > 0.0)?;
            let used = util::get_num(b, "currentUsageWithPrecision")?;
            Some(Window::new(
                "Month (credits)",
                used / limit * 100.0,
                util::get_epoch(b, "nextDateReset"),
                Some(MONTH),
            ))
        })
        .collect()
}

impl Provider for Kiro {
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
        let Some((tok, arn)) = read_db() else {
            return Some(Report::new(KIND, NAME, Status::LoggedOut));
        };
        let host = if arn.as_deref().is_some_and(|a| a.contains("eu-central-1")) {
            "https://q.eu-central-1.amazonaws.com/"
        } else {
            "https://codewhisperer.us-east-1.amazonaws.com/"
        };
        let body = arn.map_or_else(|| json!({}), |a| json!({"profileArn": a}));
        let bearer = format!("Bearer {tok}");
        let (s, resp) = util::http_post(
            host,
            &[
                ("Authorization", &bearer),
                ("Content-Type", "application/x-amz-json-1.0"),
                ("X-Amz-Target", "AmazonCodeWhispererService.GetUsageLimits"),
            ],
            &body,
        );
        let wins = resp.filter(|_| s == 200).map(|b| parse(&b)).unwrap_or_default();
        Some(if wins.is_empty() {
            Report::new(KIND, NAME, Status::Error).note(util::http_error("kiro-cli", s))
        } else {
            Report::ok(KIND, NAME, None, wins, Source::Api)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credits() {
        let body = json!({"usageBreakdownList": [{"resourceType": "CREDIT", "currentUsageWithPrecision": 25.0, "usageLimitWithPrecision": 50.0, "nextDateReset": 4070908800i64},
            {"resourceType": "OTHER", "currentUsageWithPrecision": 1, "usageLimitWithPrecision": 1}]});
        let w = parse(&body);
        assert_eq!((w.len(), w[0].percent, w[0].resets_at), (1, 50.0, Some(4_070_908_800)));
    }
}
