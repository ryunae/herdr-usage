//! oh-my-pi (`omp`). Reads omp's own cached limits from its SQLite DB (read-only, no network).
//! The credentials table's secret column is never read.
//! Table reference: senna-lang/herdr-agent-usage `internal/providers/omp/usagehistory.go`.

use super::{Detect, Login, Provider};
use crate::model::{HOUR, MONTH, Report, Source, Status, WEEK, Window};
use crate::util;
use rusqlite::{Connection, OpenFlags};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub struct Omp;
pub static P: Omp = Omp;
const KIND: &str = "omp";
const NAME: &str = "oh-my-pi";

const D: Detect = Detect {
    bins: &["omp"],
    dirs: &[".omp/agent"],
    login: &[Login::File(".omp/agent/agent.db")],
};

fn db_path() -> PathBuf {
    util::env_dir("PI_CONFIG_DIR", ".omp/agent").join("agent.db")
}

fn secs_for(text: &str) -> Option<i64> {
    let t = text.to_lowercase();
    if t.contains("5h") || t.contains("5 h") || t.contains("session") {
        Some(5 * HOUR)
    } else if t.contains("week") || t.contains("7d") {
        Some(WEEK)
    } else if t.contains("month") || t.contains("30d") {
        Some(MONTH)
    } else {
        None
    }
}

/// label, used %, resets_at, email, recorded_at (ms).
type Row = (String, f64, Option<i64>, Option<String>, i64);

/// Latest row per (provider, limit_id): (label, used %, resets_at, email, recorded_at).
pub fn read(db: &Path) -> rusqlite::Result<(Vec<Window>, Option<String>, Option<i64>)> {
    let conn = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    let mut stmt = conn.prepare(
        "SELECT provider, limit_id, COALESCE(window_label, label, limit_id), used_fraction, resets_at, email, recorded_at \
         FROM usage_history ORDER BY recorded_at",
    )?;
    let mut latest: HashMap<(String, String), Row> = HashMap::new();
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, f64>(3)?,
            r.get::<_, Option<i64>>(4)?,
            r.get::<_, Option<String>>(5)?,
            r.get::<_, i64>(6)?,
        ))
    })?;
    for row in rows.flatten() {
        let (prov, id, label, frac, reset, email, rec) = row;
        latest.insert(
            (prov.clone(), id),
            (format!("{prov} {label}"), frac * 100.0, reset.map(|ms| ms / 1000), email, rec),
        );
    }
    let mut items: Vec<_> = latest.into_values().collect();
    items.sort_by(|a, b| a.0.cmp(&b.0));
    let email = items.iter().find_map(|i| i.3.clone());
    let observed = items.iter().map(|i| i.4 / 1000).max();
    let wins = items
        .into_iter()
        .map(|(label, pct, reset, _, _)| Window::new(label.clone(), pct, reset, secs_for(&label)))
        .collect();
    Ok((wins, email, observed))
}

impl Provider for Omp {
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
        Some(match read(&db_path()) {
            Ok((wins, email, observed)) if !wins.is_empty() => Report::ok(KIND, NAME, email, wins, Source::Local).observed(observed),
            _ => Report::new(KIND, NAME, Status::NoInfo).note("omp has no cached usage yet."),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latest_row_per_limit() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("agent.db");
        let c = Connection::open(&db).unwrap();
        c.execute_batch(
            "CREATE TABLE usage_history (provider TEXT, account_key TEXT, email TEXT, account_id TEXT, limit_id TEXT, label TEXT, \
             window_label TEXT, used_fraction REAL, status TEXT, resets_at INTEGER, recorded_at INTEGER);
             INSERT INTO usage_history VALUES ('anthropic','k','a@example.com','i','anthropic:7d','Weekly','Week',0.10,'ok',4070908800000,1);
             INSERT INTO usage_history VALUES ('anthropic','k','a@example.com','i','anthropic:7d','Weekly','Week',0.30,'ok',4070908800000,2);",
        )
        .unwrap();
        let (w, email, _) = read(&db).unwrap();
        assert_eq!(w.len(), 1);
        assert!(w[0].is_week() && (w[0].percent - 30.0).abs() < 1e-9);
        assert_eq!(email.as_deref(), Some("a@example.com"));
    }
}
