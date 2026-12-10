//! `herdr-usage sidebar`: pushes usage, model and effort of each agent pane to herdr as
//! sidebar tokens (`herdr pane report-metadata`). The user's `[ui.sidebar.agents]` rows
//! decide where they show; `--print-config` prints rows to paste.

use crate::model::Report;
use crate::{providers, util};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

const SOURCE: &str = "ryunae.herdr-usage";
/// Tokens vanish after this long without a refresh, so a stopped plugin leaves no old numbers.
const TTL_MS: &str = "600000";
/// How far back to look for the last model: a short tail first, then a long one (a pasted
/// image alone can fill the short one).
const TAILS: [u64; 2] = [512 * 1024, 16 * 1024 * 1024];
const TOKENS: [&str; 6] = ["usage", "usage_low", "usage_mid", "usage_high", "model", "effort"];

pub const CONFIG: &str = r##"# Paste into herdr's config.toml, then run: herdr server reload-config
[ui.sidebar.agents]
rows = [
  ["state_icon", "workspace", "tab"],
  ["agent", "$model", "$effort",
   { token = "$usage_low", fg = "#a6e3a1" },
   { token = "$usage_mid", fg = "#f9e2af" },
   { token = "$usage_high", fg = "#f38ba8" }],
]"##;

fn band(percent: f64) -> &'static str {
    match percent {
        p if p >= 80.0 => "usage_high",
        p if p >= 50.0 => "usage_mid",
        _ => "usage_low",
    }
}

/// "claude-opus-5-5-20261201" -> "opus-5.5"; other names are kept.
fn short_model(m: &str) -> String {
    let mut parts: Vec<&str> = m.strip_prefix("claude-").unwrap_or(m).split('-').collect();
    let num = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if parts.len() > 1 && parts.last().is_some_and(|s| s.len() == 8 && num(s)) {
        parts.pop();
    }
    let n = parts.len();
    if m.starts_with("claude-") && n >= 3 && num(parts[n - 1]) && num(parts[n - 2]) {
        let minor = parts.pop().unwrap_or_default();
        let major = parts.pop().unwrap_or_default();
        return format!("{}-{major}.{minor}", parts.join("-"));
    }
    parts.join("-")
}

fn short_effort(e: &str) -> &str {
    if e == "medium" { "med" } else { e }
}

/// Model and effort from the last record of `kind` in a session log, newest first.
fn last_model(lines: &[String], kind: &str, model: &str, effort: &str) -> Option<(String, Option<String>)> {
    let tag = format!("\"type\":\"{kind}\"");
    lines.iter().rev().filter(|l| l.contains(&tag)).find_map(|l| {
        let v: Value = serde_json::from_str(l).ok()?;
        (util::get_str(&v, "type") == Some(kind)).then_some(())?;
        let m = util::get_str(&v, model).filter(|m| !m.starts_with('<'))?;
        Some((m.to_string(), util::get_str(&v, effort).map(str::to_string)))
    })
}

fn session_file(agent: &str, id: &str) -> Option<PathBuf> {
    match agent {
        "claude" => std::fs::read_dir(util::env_dir("CLAUDE_CONFIG_DIR", ".claude").join("projects"))
            .ok()?
            .flatten()
            .map(|d| d.path().join(format!("{id}.jsonl")))
            .find(|p| p.exists()),
        "codex" => {
            // ponytail: walks every rollout file per call; cache the path if sessions/ gets slow.
            let (mut found, end) = (vec![], format!("-{id}.jsonl"));
            util::walk(
                &util::env_dir("CODEX_HOME", ".codex").join("sessions"),
                &|n| n.ends_with(&end),
                &mut found,
            );
            found.pop()
        }
        _ => None,
    }
}

/// Antigravity's model setting, e.g. "Gemini 4 Neon (Medium)": one setting for all its panes.
fn agy_model(setting: &str) -> (String, Option<String>) {
    match setting.rsplit_once(" (") {
        Some((m, e)) if e.ends_with(')') => (m.to_string(), Some(short_effort(&e[..e.len() - 1].to_lowercase()).to_string())),
        _ => (setting.to_string(), None),
    }
}

fn model_effort(agent: &str, id: &str) -> Option<(String, Option<String>)> {
    if agent == "agy" {
        let v = util::read_json(&util::home_path(".gemini/antigravity-cli/settings.json"))?;
        return Some(agy_model(util::get_str(&v, "model")?));
    }
    // The id becomes a file name.
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return None;
    }
    let (m, e) = match agent {
        "grok" => {
            // Grok Build keeps both in small files next to the session.
            let dir = util::home_path(".grok/agent-host/sessions").join(id);
            let read = |f: &str| std::fs::read_to_string(dir.join(f)).ok();
            let line = |s: String, last: bool| {
                let mut l = s.lines().filter(|l| !l.trim().is_empty());
                (if last { l.next_back() } else { l.next() }).map(|l| l.trim().to_string())
            };
            let model = line(read("grok-session-model")?, false)?;
            (model, read("grok-session-effort").and_then(|s| line(s, true)))
        }
        _ => {
            let file = session_file(agent, id)?;
            TAILS.iter().find_map(|&n| {
                let lines = util::tail_lines(&file, n);
                match agent {
                    "claude" => last_model(&lines, "assistant", "message.model", "effort"),
                    _ => last_model(&lines, "turn_context", "payload.model", "payload.effort"),
                }
            })?
        }
    };
    Some((short_model(&m), e.map(|e| short_effort(&e).to_string())))
}

/// `NAME=VALUE` for every token; an empty value clears that token in herdr.
fn tokens(report: Option<&Report>, me: Option<(String, Option<String>)>) -> Vec<String> {
    let usage = report.and_then(|r| {
        let w = r.primary()?;
        Some((format!("{}{:.0}%", if r.approx() { "~" } else { "" }, w.percent), band(w.percent)))
    });
    let (model, effort) = me.map_or((None, None), |(m, e)| (Some(m), e));
    TOKENS
        .iter()
        .map(|name| {
            let value = match *name {
                "model" => model.as_deref(),
                "effort" => effort.as_deref(),
                "usage" => usage.as_ref().map(|u| u.0.as_str()),
                n => usage.as_ref().filter(|u| u.1 == n).map(|u| u.0.as_str()),
            };
            format!("{name}={}", value.unwrap_or_default())
        })
        .collect()
}

fn herdr() -> Option<PathBuf> {
    std::env::var_os("HERDR_BIN_PATH")
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .or_else(|| util::which(&["herdr"]))
}

fn report(bin: &Path, pane: &str, tokens: &[String]) -> Result<(), String> {
    let mut args = vec!["pane", "report-metadata", pane, "--source", SOURCE, "--ttl-ms", TTL_MS];
    for t in tokens {
        args.extend(["--token", t]);
    }
    util::run(bin, &args, Duration::from_secs(5)).map(|_| ())
}

/// Sends tokens to every agent pane; returns how many panes were updated.
pub fn push(reports: &[Report]) -> Result<usize, String> {
    let bin = herdr().ok_or("`herdr` not found")?;
    let out = util::run(&bin, &["pane", "list"], Duration::from_secs(5))?;
    let list: Value = serde_json::from_str(&out).map_err(|_| "`herdr pane list` printed no JSON")?;
    let panes = util::get(&list, "result.panes")
        .and_then(Value::as_array)
        .ok_or("no pane list (is herdr running?)")?;
    let by_kind = |k: &str| reports.iter().find(|r| r.kind == k);
    let mut sent = 0;
    for p in panes {
        let (Some(id), Some(agent)) = (util::get_str(p, "pane_id"), util::get_str(p, "agent")) else {
            continue;
        };
        // Cursor and Grok Build on one plan: the numbers live on the Grok row.
        let kind = if agent == "cursor" && providers::grok_on_cursor_plan() {
            "grok"
        } else {
            agent
        };
        let me = model_effort(agent, util::get_str(p, "agent_session.value").unwrap_or_default());
        if report(&bin, id, &tokens(by_kind(kind), me)).is_ok() {
            sent += 1;
        }
    }
    Ok(sent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Source, WEEK, Window};

    #[test]
    fn shortens_models_and_efforts() {
        assert_eq!(short_model("claude-opus-5-5"), "opus-5.5");
        assert_eq!(short_model("claude-haiku-5-5-20261201"), "haiku-5.5");
        assert_eq!(short_model("gpt-6.1-terra"), "gpt-6.1-terra");
        assert_eq!((short_effort("medium"), short_effort("max")), ("med", "max"));
        assert_eq!(agy_model("Gemini 4 Neon (Medium)"), ("Gemini 4 Neon".into(), Some("med".into())));
        assert_eq!(agy_model("Gemini 4 Neon"), ("Gemini 4 Neon".into(), None));
    }

    #[test]
    fn reads_last_model_from_session_logs() {
        let claude: Vec<String> = [
            r#"{"type":"assistant","effort":"low","message":{"model":"claude-opus-5-5"}}"#,
            r#"{"type":"assistant","effort":"max","message":{"model":"claude-sonnet-5-5"}}"#,
            r#"{"type":"assistant","message":{"model":"<synthetic>"}}"#,
            r#"{"type":"user"}"#,
            "half a li",
        ]
        .map(String::from)
        .into();
        assert_eq!(
            last_model(&claude, "assistant", "message.model", "effort"),
            Some(("claude-sonnet-5-5".into(), Some("max".into())))
        );
        let codex = vec![r#"{"type":"turn_context","payload":{"model":"gpt-6.1-terra","effort":"high"}}"#.to_string()];
        assert_eq!(
            last_model(&codex, "turn_context", "payload.model", "payload.effort"),
            Some(("gpt-6.1-terra".into(), Some("high".into())))
        );
        assert_eq!(model_effort("claude", "../x"), None);
    }

    #[test]
    fn tokens_set_one_band_and_clear_the_rest() {
        let at = |p: f64| {
            let w = Window::new("Week", p, Some(util::now() + 999), Some(WEEK));
            Report::ok("x", "X", None, vec![w], Source::Api)
        };
        assert_eq!(
            tokens(Some(&at(54.0)), Some(("opus-5.5".into(), Some("max".into())))),
            [
                "usage=54%",
                "usage_low=",
                "usage_mid=54%",
                "usage_high=",
                "model=opus-5.5",
                "effort=max"
            ]
        );
        assert_eq!(tokens(Some(&at(80.0)), None)[3], "usage_high=80%");
        let mut stale = at(9.0);
        stale.stale = true;
        assert_eq!(tokens(Some(&stale), None)[1], "usage_low=~9%");
        assert!(tokens(None, None).iter().all(|t| t.ends_with('=')));
    }
}
