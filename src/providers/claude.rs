//! Claude Code. Order: OAuth usage API (Keychain / .credentials.json token) ->
//! `~/.claude.json` cachedUsageUtilization -> `claude -p /usage` text. No statusLine setup needed.

use super::{Detect, Login, Provider};
use crate::model::{HOUR, Report, Source, Status, WEEK, Window};
use crate::util;
use chrono::{Datelike, TimeZone};
use serde_json::Value;
use std::time::Duration;

pub struct Claude;
pub static P: Claude = Claude;
const KIND: &str = "claude";
const NAME: &str = "Claude Code";

const D: Detect = Detect {
    bins: &["claude"],
    dirs: &[".claude"],
    login: &[
        Login::Json(".claude.json", &["oauthAccount.emailAddress"]),
        Login::Json(".claude/.credentials.json", &["claudeAiOauth.accessToken"]),
    ],
};

const API_WINDOWS: [(&str, &str, i64); 4] = [
    ("five_hour", "5h", 5 * HOUR),
    ("seven_day", "Week", WEEK),
    ("seven_day_opus", "Week (Opus)", WEEK),
    ("seven_day_sonnet", "Week (Sonnet)", WEEK),
];

pub fn parse_api(body: &Value) -> Vec<Window> {
    API_WINDOWS
        .iter()
        .filter_map(|(key, label, secs)| {
            let w = body.get(*key)?;
            let pct = util::get_num(w, "utilization")?;
            Some(Window::new(*label, pct, util::get_epoch(w, "resets_at"), Some(*secs)))
        })
        .collect()
}

fn month(m: &str) -> Option<u32> {
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
        .iter()
        .position(|x| *x == m)
        .map(|i| i as u32 + 1)
}

/// "Dec 15 at 8am (Asia/Seoul)" / "Jan 3 at 5:30pm" -> epoch. The text has no year.
fn parse_reset(text: &str, now: i64) -> Option<i64> {
    let (date, tz) = match text.split_once(" (") {
        Some((d, rest)) => (d.trim(), rest.trim_end_matches(')').parse::<chrono_tz::Tz>().ok()),
        None => (text.trim(), None),
    };
    let mut parts = date.split_whitespace();
    let mon = month(parts.next()?)?;
    let day: u32 = parts.next()?.trim_end_matches(',').parse().ok()?;
    let (mut hour, mut minute) = (0, 0);
    if parts.next() == Some("at") {
        let t = parts.next()?.to_ascii_lowercase();
        let pm = t.ends_with("pm");
        let t = t.trim_end_matches("am").trim_end_matches("pm");
        let (h, m) = t.split_once(':').unwrap_or((t, "0"));
        hour = h.parse::<u32>().ok()? % 12 + if pm { 12 } else { 0 };
        minute = m.parse().ok()?;
    }
    let tz = tz.unwrap_or(chrono_tz::UTC);
    let local_now = tz.timestamp_opt(now, 0).single()?;
    let at = |year| {
        tz.with_ymd_and_hms(year, mon, day, hour, minute, 0)
            .earliest()
            .map(|d| d.timestamp())
    };
    let t = at(local_now.year())?;
    if t < now - 86_400 { at(local_now.year() + 1) } else { Some(t) }
}

/// `claude -p /usage` lines such as
/// "Current week (all models): 1% used · resets Dec 15 at 8am (Asia/Seoul)".
pub fn parse_cli(text: &str, now: i64) -> Vec<Window> {
    let mut out = vec![];
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("Current ") else {
            continue;
        };
        let Some((head, tail)) = rest.split_once(':') else { continue };
        let Some(pct) = tail.trim().split('%').next().and_then(|p| p.trim().parse::<f64>().ok()) else {
            continue;
        };
        let reset = tail.split_once("resets ").and_then(|(_, r)| parse_reset(r, now));
        let w = if head.starts_with("session") {
            Window::new("5h", pct, reset, Some(5 * HOUR))
        } else if let Some(scope) = head.strip_prefix("week") {
            let scope = scope.trim().trim_start_matches('(').trim_end_matches(')');
            let label = if scope.is_empty() || scope == "all models" {
                "Week".to_string()
            } else {
                format!("Week ({scope})")
            };
            Window::new(label, pct, reset, Some(WEEK))
        } else {
            continue;
        };
        out.push(w);
    }
    out
}

fn account() -> Option<String> {
    util::read_json(&util::home_path(".claude.json")).and_then(|v| util::get_str(&v, "oauthAccount.emailAddress").map(str::to_string))
}

/// Unexpired access token. Claude Code keeps its login in the Keychain item
/// "Claude Code-credentials" under the login user's account name; other items with the same
/// service name (e.g. account "unknown") can be left over and hold no token, so the account
/// is named first. Expired tokens are skipped: only Claude Code refreshes them.
fn token() -> Option<String> {
    let from = |v: Value| {
        let expired = util::get_epoch(&v, "claudeAiOauth.expiresAt").is_some_and(|e| e < util::now());
        util::get_str(&v, "claudeAiOauth.accessToken")
            .filter(|_| !expired)
            .map(str::to_string)
    };
    let user = std::env::var("USER").ok();
    [user.as_deref(), None]
        .into_iter()
        .find_map(|a| {
            util::keychain("Claude Code-credentials", a)
                .and_then(|s| serde_json::from_str(&s).ok())
                .and_then(from)
        })
        .or_else(|| util::read_json(&util::env_dir("CLAUDE_CONFIG_DIR", ".claude").join(".credentials.json")).and_then(from))
}

fn local(acct: &Option<String>) -> Option<Report> {
    let v = util::read_json(&util::home_path(".claude.json"))?;
    let cache = v.get("cachedUsageUtilization")?;
    let wins = parse_api(cache.get("utilization")?);
    if wins.is_empty() {
        return None;
    }
    let observed = (util::get_num(cache, "fetchedAtMs")? / 1000.0) as i64;
    Some(Report::ok(KIND, NAME, acct.clone(), wins, Source::Local).observed(Some(observed)))
}

/// How old Claude Code's own usage cache may be before `claude -p /usage` is asked instead.
const FRESH: i64 = 15 * 60;

/// After the API: a fresh cache wins; else the CLI; else the old cache, marked stale.
fn after_api(cached: Option<Report>, cli: impl FnOnce() -> Result<Report, String>, now: i64) -> Option<Report> {
    if cached.as_ref().is_some_and(|c| now - c.observed_at <= FRESH) {
        return cached;
    }
    cli().map_or_else(
        |why| {
            let note = format!("`claude -p /usage` failed ({why}); showing Claude Code's last cached numbers.");
            cached.map(|c| Report { stale: true, ..c }.note(note))
        },
        Some,
    )
}

fn cli(acct: &Option<String>) -> Result<Report, String> {
    let bin = D.bin().ok_or("`claude` not found")?;
    let out = util::run(&bin, &["-p", "/usage"], Duration::from_secs(45))?;
    let wins = parse_cli(&out, util::now());
    if wins.is_empty() {
        return Err("it printed no usage lines".into());
    }
    Ok(Report::ok(KIND, NAME, acct.clone(), wins, Source::Cli))
}

impl Provider for Claude {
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
        let (acct, token) = (account(), token());
        if acct.is_none() && token.is_none() {
            return Some(Report::new(KIND, NAME, Status::LoggedOut));
        }
        let mut status = None;
        if let Some(t) = &token {
            let auth = format!("Bearer {t}");
            let (s, body) = util::http_get(
                "https://api.anthropic.com/api/oauth/usage",
                &[("Authorization", &auth), ("anthropic-beta", "oauth-2025-04-20")],
            );
            let wins = body.filter(|_| s == 200).map(|b| parse_api(&b)).unwrap_or_default();
            if !wins.is_empty() {
                return Some(Report::ok(KIND, NAME, acct, wins, Source::Api));
            }
            status = Some(s);
        }
        after_api(local(&acct), || cli(&acct), util::now()).or_else(|| {
            let note = status
                .map(|s| util::http_error("claude", s))
                .unwrap_or_else(|| "Could not read usage.".into());
            Some(Report::new(KIND, NAME, Status::Error).account(acct).note(note))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_tz::Asia::Seoul;
    use serde_json::json;

    fn seoul(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> i64 {
        Seoul.with_ymd_and_hms(y, mo, d, h, mi, 0).unwrap().timestamp()
    }

    #[test]
    fn old_cache_yields_to_cli() {
        let now = util::now();
        let week = |pct| vec![Window::new("Week", pct, Some(now + 86_400), Some(WEEK))];
        let cached = |age| Some(Report::ok(KIND, NAME, None, week(1.0), Source::Local).observed(Some(now - age)));
        let cli = || Ok(Report::ok(KIND, NAME, None, week(7.0), Source::Cli));
        // 5 hours old: the CLI's 7% wins over the cached 1%.
        assert_eq!(after_api(cached(5 * HOUR), cli, now).unwrap().windows[0].percent, 7.0);
        // Old cache and the CLI fails: cached numbers, marked stale.
        let r = after_api(cached(5 * HOUR), || Err("timed out after 45s".into()), now).unwrap();
        assert!(r.stale && r.windows[0].percent == 1.0);
        assert!(r.note.unwrap().contains("timed out after 45s"));
        // Fresh cache: used without running the CLI.
        let r = after_api(cached(60), || panic!("CLI must not run"), now).unwrap();
        assert_eq!((r.windows[0].percent, r.stale), (1.0, false));
    }

    #[test]
    fn api_windows() {
        let body = json!({
            "five_hour": {"utilization": 50, "resets_at": "2099-01-01T00:00:00Z"},
            "seven_day": {"utilization": 33.5, "resets_at": "2099-01-02T00:00:00+00:00"},
            "seven_day_opus": null
        });
        let w: Vec<_> = parse_api(&body).into_iter().map(|w| (w.label, w.percent)).collect();
        assert_eq!(w, vec![("5h".to_string(), 50.0), ("Week".to_string(), 33.5)]);
    }

    #[test]
    fn cli_text() {
        let text = "You are currently using your subscription\n\n\
            Current week (all models): 1% used · resets Dec 15 at 8am (Asia/Seoul)\n\
            Current week (Fable): 0% used · resets Dec 15 at 8am (Asia/Seoul)\n";
        // Far ahead: a window whose reset time has passed by the real clock counts as 0%.
        let now = seoul(2099, 12, 8, 10, 0);
        let w = parse_cli(text, now);
        assert_eq!(w.len(), 2);
        assert_eq!((w[0].label.as_str(), w[0].percent), ("Week", 1.0));
        assert_eq!(w[1].label, "Week (Fable)");
        assert_eq!(w[0].resets_at, Some(seoul(2099, 12, 15, 8, 0)));
    }

    #[test]
    fn cli_year_rollover_and_pm() {
        let now = seoul(2026, 12, 30, 12, 0);
        let w = parse_cli("Current week (all models): 40% used · resets Jan 3 at 5:30pm (Asia/Seoul)", now);
        assert_eq!(w[0].resets_at, Some(seoul(2027, 1, 3, 17, 30)));
        assert!(parse_cli("no usage here", now).is_empty());
    }
}
