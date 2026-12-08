//! Amp. Asks the CLI: `amp usage` text ("N% remaining today", "Amp Free: $X/$Y remaining").
//! Line formats reference: steipete/CodexBar `Providers/Amp/AmpUsageParser.swift`.

use super::{Detect, Provider};
use crate::model::{DAY, Report, Source, Status, Window};
use crate::util;
use std::time::Duration;

pub struct Amp;
pub static P: Amp = Amp;
const KIND: &str = "amp";
const NAME: &str = "Amp";

const D: Detect = Detect {
    bins: &["amp"],
    dirs: &[],
    login: &[],
};

fn money(s: &str) -> Option<f64> {
    s.trim().trim_start_matches('$').replace(',', "").parse().ok()
}

pub fn parse(text: &str) -> (bool, Vec<Window>) {
    let signed_in = text.contains("Signed in as");
    let mut wins = vec![];
    for line in text.lines().map(str::trim) {
        if let Some(i) = line.find("% remaining today") {
            let n = line[..i]
                .rsplit(|c: char| !c.is_ascii_digit() && c != '.')
                .next()
                .and_then(|n| n.parse::<f64>().ok());
            if let Some(n) = n {
                wins.push(Window::new("Day", 100.0 - n, None, Some(DAY)));
            }
        } else if let Some(rest) = line.strip_prefix("Amp Free:")
            && let Some((amounts, _)) = rest.split_once(" remaining")
            && let Some((left, total)) = amounts.split_once('/')
            && let (Some(l), Some(t)) = (money(left), money(total))
            && t > 0.0
        {
            wins.push(Window::new("Free credits", (1.0 - l / t) * 100.0, None, None));
        }
    }
    (signed_in, wins)
}

impl Provider for Amp {
    fn kind(&self) -> &'static str {
        KIND
    }
    fn name(&self) -> &'static str {
        NAME
    }
    fn fetch(&self) -> Option<Report> {
        let bin = D.bin()?;
        let out = util::run(&bin, &["usage"], Duration::from_secs(30)).unwrap_or_default();
        let (signed_in, wins) = parse(&out);
        Some(match (signed_in || util::env_set("AMP_API_KEY"), wins.is_empty()) {
            (false, _) => Report::new(KIND, NAME, Status::LoggedOut),
            (true, true) => Report::new(KIND, NAME, Status::NoInfo).note("Paid credits only; no usage limit."),
            (true, false) => Report::ok(KIND, NAME, None, wins, Source::Cli),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_text() {
        let (s, w) =
            parse("Signed in as someone\nAmp Free: $3.50/$10 remaining (replenishes +$0.42/hour)\nIndividual credits: $0 remaining\n");
        assert!(s);
        assert!((w[0].percent - 65.0).abs() < 1e-9);
        let (_, w) = parse("Signed in as x\n  80% remaining today (resets daily)");
        assert_eq!((w[0].label.as_str(), w[0].percent), ("Day", 20.0));
        assert!(!parse("Not signed in").0);
    }
}
