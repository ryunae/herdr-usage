//! What every provider reports.

use serde::{Deserialize, Serialize};

pub const HOUR: i64 = 3600;
pub const DAY: i64 = 24 * HOUR;
pub const WEEK: i64 = 7 * DAY;
pub const MONTH: i64 = 30 * DAY;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// At least one usage window.
    Ok,
    /// Logged in, but no limit information is available.
    NoInfo,
    /// Installed, no login found.
    LoggedOut,
    /// Logged in, fetching failed and nothing usable is cached.
    Error,
}

impl Status {
    pub fn text(self) -> &'static str {
        match self {
            Status::Ok => "OK",
            Status::NoInfo => "No limit info",
            Status::LoggedOut => "Not logged in",
            Status::Error => "Error",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Api,
    Cli,
    Local,
}

impl Source {
    pub fn text(self) -> &'static str {
        match self {
            Source::Api => "API",
            Source::Cli => "CLI",
            Source::Local => "local",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Window {
    pub label: String,
    /// Percent used, 0-100 (can exceed 100 on overage).
    pub percent: f64,
    /// Unix seconds.
    pub resets_at: Option<i64>,
    /// Window length in seconds, when known.
    pub seconds: Option<i64>,
}

impl Window {
    /// A window whose reset time has already passed is back to 0%.
    pub fn new(label: impl Into<String>, percent: f64, resets_at: Option<i64>, seconds: Option<i64>) -> Self {
        let percent = match resets_at {
            Some(r) if r < crate::util::now() => 0.0,
            _ => percent,
        };
        Window {
            label: label.into(),
            percent,
            resets_at,
            seconds,
        }
    }

    pub fn is_week(&self) -> bool {
        self.seconds.is_some_and(|s| (s - WEEK).abs() <= 3 * HOUR)
    }
}

/// Label a window from its length: "5h", "Week", "Day", "Month", "Nd".
pub fn label_for(seconds: i64) -> String {
    match seconds {
        s if (s - WEEK).abs() <= 3 * HOUR => "Week".into(),
        s if (s - DAY).abs() <= HOUR => "Day".into(),
        s if (s - MONTH).abs() <= 2 * DAY => "Month".into(),
        s if s >= DAY => format!("{}d", (s as f64 / DAY as f64).round() as i64),
        s => format!("{}h", (s as f64 / HOUR as f64).round().max(1.0) as i64),
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub kind: String,
    pub name: String,
    pub status: Status,
    pub account: Option<String>,
    pub windows: Vec<Window>,
    pub source: Option<Source>,
    /// Short human text: error reason or hint.
    pub note: Option<String>,
    /// Unix seconds the numbers were observed.
    pub observed_at: i64,
    #[serde(default)]
    pub stale: bool,
}

impl Report {
    pub fn new(kind: &str, name: &str, status: Status) -> Self {
        Report {
            kind: kind.into(),
            name: name.into(),
            status,
            account: None,
            windows: vec![],
            source: None,
            note: None,
            observed_at: crate::util::now(),
            stale: false,
        }
    }

    pub fn ok(kind: &str, name: &str, account: Option<String>, windows: Vec<Window>, source: Source) -> Self {
        Report {
            account,
            windows,
            source: Some(source),
            ..Report::new(kind, name, Status::Ok)
        }
    }

    pub fn account(mut self, account: Option<String>) -> Self {
        self.account = account;
        self
    }

    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    pub fn observed(mut self, at: Option<i64>) -> Self {
        if let Some(t) = at {
            self.observed_at = t;
        }
        self
    }

    /// The window for the summary row: weekly if present, else the longest.
    pub fn primary(&self) -> Option<&Window> {
        self.windows
            .iter()
            .find(|w| w.is_week())
            .or_else(|| self.windows.iter().max_by_key(|w| w.seconds.unwrap_or(0)))
    }

    /// Numbers come from a local record or an older successful fetch.
    pub fn approx(&self) -> bool {
        self.stale || self.source == Some(Source::Local)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primary_prefers_week_then_longest() {
        let future = crate::util::now() + DAY;
        let five_h = Window::new("5h", 80.0, Some(future), Some(5 * HOUR));
        let mut r = Report::ok(
            "x",
            "X",
            None,
            vec![five_h.clone(), Window::new("Week", 10.0, Some(future), Some(WEEK))],
            Source::Api,
        );
        assert_eq!(r.primary().unwrap().label, "Week");
        r.windows = vec![five_h, Window::new("Day", 10.0, Some(future), Some(DAY))];
        assert_eq!(r.primary().unwrap().label, "Day");
        assert!(Report::new("x", "X", Status::NoInfo).primary().is_none());
    }

    #[test]
    fn rolled_over_window_is_zero() {
        let past = crate::util::now() - 60;
        assert_eq!(Window::new("Week", 91.0, Some(past), Some(WEEK)).percent, 0.0);
        assert_eq!(Window::new("Week", 91.0, Some(past + 3600), Some(WEEK)).percent, 91.0);
    }

    #[test]
    fn labels() {
        assert_eq!(label_for(WEEK), "Week");
        assert_eq!(label_for(5 * HOUR), "5h");
        assert_eq!(label_for(DAY), "Day");
        assert_eq!(label_for(MONTH), "Month");
    }
}
