//! One module per herdr agent kind. Each exposes a `Provider`.
//!
//! `fetch()` returns `None` when the agent is not installed (the row is hidden), otherwise a
//! report with one of the four statuses.

use crate::model::{Report, Status};
use crate::util;
use std::path::PathBuf;

mod agy;
mod amp;
mod claude;
mod cline;
mod codex;
mod copilot;
mod cursor;
mod devin;
mod droid;
mod gemini;
mod grok;
mod hermes;
mod kilo;
mod kimi;
mod kiro;
mod letta;
mod maki;
mod mastracode;
mod muse;
mod omp;
mod opencode;
mod pi;
mod qodercli;
mod qwen;

/// Cursor and Grok Build share one plan (Grok Build signs in through Cursor).
pub fn grok_on_cursor_plan() -> bool {
    grok::on_cursor_plan()
}

pub trait Provider: Sync {
    fn kind(&self) -> &'static str;
    fn name(&self) -> &'static str;
    fn fetch(&self) -> Option<Report>;
}

/// All providers, in herdr's `--kind` order.
pub fn all() -> Vec<&'static dyn Provider> {
    vec![
        &pi::P,
        &claude::P,
        &codex::P,
        &gemini::P,
        &cursor::P,
        &devin::P,
        &agy::P,
        &cline::P,
        &omp::P,
        &mastracode::P,
        &opencode::P,
        &copilot::P,
        &kimi::P,
        &kiro::P,
        &droid::P,
        &amp::P,
        &grok::P,
        &hermes::P,
        &kilo::P,
        &qodercli::P,
        &qwen::P,
        &letta::P,
        &maki::P,
        &muse::P,
    ]
}

/// One piece of evidence that an agent is logged in.
pub enum Login {
    /// File exists (path relative to $HOME).
    File(&'static str),
    /// JSON file (relative to $HOME) has a non-empty value at any of these dotted paths.
    Json(&'static str, &'static [&'static str]),
    /// Environment variable is set.
    Env(&'static str),
    /// macOS Keychain item exists (value not read).
    Keychain(&'static str),
}

impl Login {
    fn holds(&self) -> bool {
        match self {
            Login::File(p) => util::home_path(p).exists(),
            Login::Json(p, keys) => util::read_json(&util::home_path(p)).is_some_and(|v| keys.iter().any(|k| util::has(&v, k))),
            Login::Env(v) => util::env_set(v),
            Login::Keychain(s) => util::keychain_exists(s),
        }
    }
}

/// Install / login detection shared by every provider.
pub struct Detect {
    pub bins: &'static [&'static str],
    /// Directories (relative to $HOME) whose presence also means "installed".
    pub dirs: &'static [&'static str],
    pub login: &'static [Login],
}

impl Detect {
    pub fn bin(&self) -> Option<PathBuf> {
        util::which(self.bins)
    }
    pub fn installed(&self) -> bool {
        self.bin().is_some() || self.dirs.iter().any(|d| util::home_path(d).exists())
    }
    pub fn logged_in(&self) -> bool {
        self.login.iter().any(Login::holds)
    }
}

/// An agent that exposes no limit information: reports installed / logged in only.
pub struct Simple {
    pub kind: &'static str,
    pub name: &'static str,
    pub detect: Detect,
    pub note: &'static str,
}

impl Provider for Simple {
    fn kind(&self) -> &'static str {
        self.kind
    }
    fn name(&self) -> &'static str {
        self.name
    }
    fn fetch(&self) -> Option<Report> {
        if let Some(r) = gate(&self.detect, self.kind, self.name) {
            return r;
        }
        Some(Report::new(self.kind, self.name, Status::NoInfo).note(self.note))
    }
}

/// Shared start of providers. `Some(answer)` means stop and return it:
/// not installed -> None, no credentials -> LoggedOut.
pub fn gate(d: &Detect, kind: &str, name: &str) -> Option<Option<Report>> {
    if !d.installed() {
        return Some(None);
    }
    (!d.logged_in()).then(|| Some(Report::new(kind, name, Status::LoggedOut)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_has_all_24_unique_kinds() {
        let kinds: Vec<_> = all().iter().map(|p| p.kind()).collect();
        assert_eq!(kinds.len(), 24);
        let mut dedup = kinds.clone();
        dedup.sort();
        dedup.dedup();
        assert_eq!(dedup.len(), 24);
        assert_eq!(
            kinds.join(","),
            "pi,claude,codex,gemini,cursor,devin,agy,cline,omp,mastracode,opencode,copilot,kimi,kiro,droid,amp,grok,hermes,kilo,qodercli,qwen,letta,maki,muse"
        );
    }
}
