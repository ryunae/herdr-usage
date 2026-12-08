//! Hermes Agent: a front end over other providers. Shows which provider it uses.

use super::{Detect, Login, Provider};
use crate::model::{Report, Status};
use crate::util;

pub struct Hermes;
pub static P: Hermes = Hermes;
const KIND: &str = "hermes";
const NAME: &str = "Hermes Agent";

const D: Detect = Detect {
    bins: &["hermes"],
    dirs: &[".hermes"],
    login: &[Login::Json(
        ".hermes/auth.json",
        &["credential_pool", "providers", "active_provider"],
    )],
};

impl Provider for Hermes {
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
        let auth = util::read_json(&util::env_dir("HERMES_HOME", ".hermes").join("auth.json")).unwrap_or_default();
        let note = match util::get_str(&auth, "active_provider") {
            Some(p) => format!("Uses {p}; its limits show on that agent's row."),
            None => "Hermes has no limits of its own.".into(),
        };
        Some(Report::new(KIND, NAME, Status::NoInfo).note(note))
    }
}
