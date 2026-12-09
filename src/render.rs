//! Text output: one line for the tab bar, a table for plain terminals, and the width-aware
//! row and detail text the TUI draws.

use crate::model::{Report, Status};
use chrono::{Local, TimeZone};

pub fn dur(seconds: i64) -> String {
    let s = seconds.max(0);
    let (d, h, m) = (s / 86_400, s % 86_400 / 3600, s % 3600 / 60);
    if d > 0 {
        format!("{d}d {h}h")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else {
        format!("{m}m")
    }
}

pub fn left(reset: Option<i64>, now: i64) -> String {
    reset.map_or_else(|| "?".into(), |r| dur(r - now))
}

pub fn when(reset: Option<i64>) -> String {
    reset
        .and_then(|r| Local.timestamp_opt(r, 0).single())
        .map_or_else(|| "?".into(), |d| d.format("%b %d %H:%M").to_string())
}

fn short_name(r: &Report) -> &str {
    r.name.split_whitespace().next().unwrap_or(&r.name)
}

/// Tab bar line: only agents with numbers. "~" marks local or stale numbers; ones recorded
/// an hour or more ago also show their age, e.g. "~9% (19h)".
pub fn line(reports: &[Report], now: i64) -> String {
    let parts: Vec<_> = reports
        .iter()
        .filter_map(|r| {
            let w = r.primary()?;
            let age = now - r.observed_at;
            let old = if r.approx() && age >= 3600 {
                format!(" ({})", dur(age).split(' ').next().unwrap_or_default())
            } else {
                String::new()
            };
            Some(format!(
                "{} {}{:.0}%{old}",
                short_name(r),
                if r.approx() { "~" } else { "" },
                w.percent
            ))
        })
        .collect();
    if parts.is_empty() {
        "no usage data".into()
    } else {
        parts.join(" · ")
    }
}

pub fn bar(percent: f64, width: usize, full: char, empty: char) -> String {
    let n = ((percent.clamp(0.0, 100.0) / 100.0) * width as f64).round() as usize;
    std::iter::repeat_n(full, n).chain(std::iter::repeat_n(empty, width - n)).collect()
}

fn source_text(r: &Report, now: i64) -> String {
    let mut s = r.source.map_or("", |s| s.text()).to_string();
    if r.approx() {
        s += &format!(", recorded {} ago", dur(now - r.observed_at));
    }
    s
}

pub fn table(reports: &[Report], now: i64) -> String {
    if reports.is_empty() {
        return "No supported agent CLI found.".into();
    }
    let blocks: Vec<String> = reports
        .iter()
        .map(|r| {
            let mut out = r.name.clone();
            if let Some(a) = &r.account {
                out += &format!("  {a}");
            }
            if r.status != Status::Ok {
                out += &format!("\n  {}", r.status.text());
                if let Some(n) = &r.note {
                    out += &format!(": {n}");
                }
                return out;
            }
            for w in &r.windows {
                out += &format!(
                    "\n  {:<20} [{}] {:5.1}%  resets {} (in {})",
                    w.label,
                    bar(w.percent, 20, '#', '-'),
                    w.percent,
                    when(w.resets_at),
                    left(w.resets_at, now)
                );
            }
            out += &format!("\n  source: {}", source_text(r, now));
            if let Some(n) = &r.note {
                out += &format!("  ({n})");
            }
            out
        })
        .collect();
    blocks.join("\n\n")
}

fn fit(s: &str, width: usize) -> String {
    s.chars().take(width).collect()
}

/// Status word for the summary row when there is no bar to show.
pub fn status_word(r: &Report) -> &'static str {
    match r.status {
        Status::Ok if r.stale => "stale",
        Status::Ok => "",
        s => s.text(),
    }
}

/// One summary row, never wider than `width` (in chars). Shrinks: bar, then reset text.
pub fn row(r: &Report, width: usize, now: i64, glyphs: (char, char)) -> String {
    let name_w = (width / 4).clamp(8, 14);
    let name = format!("{:<name_w$}", fit(&r.name, name_w));
    let Some(w) = r.primary() else {
        return fit(&format!("{name} {}", status_word(r)), width);
    };
    let pct = format!("{:>3.0}%{}", w.percent, if r.approx() { "~" } else { " " });
    let reset = format!("{} in {}", w.label, left(w.resets_at, now));
    let rest = width.saturating_sub(name_w + 1 + pct.chars().count() + 1);
    let reset_w = reset.chars().count();
    let text = if rest >= 10 + 2 + reset_w {
        let bar_w = (rest - 2 - reset_w).min(30);
        format!("{name} {} {pct} {reset}", bar(w.percent, bar_w, glyphs.0, glyphs.1))
    } else if rest >= reset_w {
        format!("{name} {pct} {reset}")
    } else {
        format!("{name} {pct}")
    };
    fit(&text, width)
}

pub fn detail(r: &Report, now: i64) -> Vec<String> {
    let mut out = vec![r.name.clone(), String::new()];
    out.push(format!("Status:  {}{}", r.status.text(), if r.stale { " (stale)" } else { "" }));
    if let Some(a) = &r.account {
        out.push(format!("Account: {a}"));
    }
    for w in &r.windows {
        out.push(format!(
            "{:<16} {:5.1}% used, resets {} (in {})",
            format!("{}:", w.label),
            w.percent,
            when(w.resets_at),
            left(w.resets_at, now)
        ));
    }
    if r.source.is_some() {
        out.push(format!("Source:  {}", source_text(r, now)));
    }
    if let Some(n) = &r.note {
        out.push(format!("Note:    {n}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Source, WEEK, Window};
    use crate::util;

    fn ok(name: &str, pct: f64, source: Source) -> Report {
        Report::ok(
            &name.to_lowercase(),
            name,
            None,
            vec![Window::new("Week", pct, Some(util::now() + 2 * 86_400), Some(WEEK))],
            source,
        )
    }

    #[test]
    fn line_and_table() {
        let rs = vec![
            ok("Codex", 15.0, Source::Api),
            ok("Grok", 55.0, Source::Local),
            Report::new("claude", "Claude Code", Status::Error).note("x"),
        ];
        let now = util::now();
        assert_eq!(line(&rs, now), "Codex 15% · Grok ~55%");
        // 19 hours later the local number shows its age; the API number is taken as exact.
        assert_eq!(line(&rs, now + 19 * 3600 + 60), "Codex 15% · Grok ~55% (19h)");
        assert_eq!(dur(2 * 86_400 + 3 * 3600), "2d 3h");
        let t = table(&rs, util::now());
        assert!(t.contains("15.0%") && t.contains("Error: x"));
    }

    #[test]
    fn row_never_exceeds_width() {
        let rows = [
            ok("Codex", 15.0, Source::Api),
            Report::new("cline", "Cline", Status::NoInfo),
            Report::new("kiro", "A very long agent name", Status::LoggedOut),
        ];
        for width in [10, 24, 40, 60, 120] {
            for r in &rows {
                assert!(row(r, width, util::now(), ('#', '-')).chars().count() <= width);
            }
        }
        assert!(row(&rows[0], 100, util::now(), ('#', '-')).contains('#'));
        assert!(!row(&rows[0], 30, util::now(), ('#', '-')).contains('#'));
        assert!(row(&rows[2], 60, util::now(), ('#', '-')).contains("Not logged in"));
    }

    #[test]
    fn detail_lines() {
        let d = detail(&ok("Codex", 15.0, Source::Api), util::now());
        assert_eq!(d[0], "Codex");
        assert!(d.iter().any(|l| l.contains("15.0% used")));
    }
}
