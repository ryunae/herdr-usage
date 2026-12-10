//! Parallel collection with a per-agent cache: each agent is fetched at most every TTL
//! seconds (failures too, so a broken endpoint is not hammered). On failure the last good
//! numbers are shown, marked stale. The cache holds numbers, times and account labels only.

use crate::model::{Report, Status};
use crate::providers::Provider;
use crate::util;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

pub const TTL: i64 = 300;

#[derive(Default, Serialize, Deserialize)]
struct Entry {
    tried_at: i64,
    result: Option<Report>,
    good: Option<Report>,
}

/// herdr's plugin state dir; outside herdr (tab bar command) the same folder by default.
/// scripts/install.sh links the binary under the same folder.
pub fn path() -> PathBuf {
    std::env::var_os("HERDR_PLUGIN_STATE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| util::env_dir("XDG_STATE_HOME", ".local/state").join("herdr/plugins/ryunae.herdr-usage"))
        .join("cache.json")
}

fn fetch_safely(p: &dyn Provider) -> Option<Report> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| p.fetch()))
        .unwrap_or_else(|_| Some(Report::new(p.kind(), p.name(), Status::Error).note("Internal error.")))
}

/// Reports for installed agents, in registry order.
pub fn collect(providers: &[&dyn Provider], force: bool) -> Vec<Report> {
    let mut cache: HashMap<String, Entry> = std::fs::read_to_string(path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let now = util::now();
    let due: Vec<_> = providers
        .iter()
        .filter(|p| force || now - cache.get(p.kind()).map_or(0, |e| e.tried_at) >= TTL)
        .collect();
    if due.is_empty() {
        return current(providers, &cache);
    }
    // Mark the attempt before fetching: a run that overlaps this one uses the cache instead
    // of calling the same services again.
    for p in &due {
        cache.entry(p.kind().to_string()).or_default().tried_at = now;
    }
    save(&cache);
    let fresh: Vec<_> = std::thread::scope(|s| {
        let handles: Vec<_> = due.iter().map(|p| s.spawn(move || fetch_safely(**p))).collect();
        handles.into_iter().map(|h| h.join().ok().flatten()).collect()
    });
    for (p, res) in due.iter().zip(fresh) {
        let e = cache.entry(p.kind().to_string()).or_default();
        if res.as_ref().is_some_and(|r| r.status == Status::Ok) {
            e.good = res.clone();
        }
        e.tried_at = now;
        e.result = res;
    }
    save(&cache);
    current(providers, &cache)
}

fn current(providers: &[&dyn Provider], cache: &HashMap<String, Entry>) -> Vec<Report> {
    providers
        .iter()
        .filter_map(|p| {
            let e = cache.get(p.kind())?;
            let r = e.result.clone()?;
            match (&r.status, &e.good) {
                (Status::Error, Some(good)) => Some(Report {
                    stale: true,
                    note: r.note,
                    ..good.clone()
                }),
                _ => Some(r),
            }
        })
        .collect()
}

fn save(cache: &HashMap<String, Entry>) {
    let file = path();
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
        let tmp = file.with_extension(format!("json.{}.tmp", std::process::id()));
        if let Ok(s) = serde_json::to_string(cache)
            && std::fs::write(&tmp, s).is_ok()
        {
            let _ = std::fs::rename(&tmp, &file);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Source, WEEK, Window};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Fake {
        kind: &'static str,
        calls: AtomicUsize,
        answers: Mutex<Vec<Option<Report>>>,
    }
    impl Provider for Fake {
        fn kind(&self) -> &'static str {
            self.kind
        }
        fn name(&self) -> &'static str {
            "Fake"
        }
        fn fetch(&self) -> Option<Report> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.answers.lock().unwrap().remove(0)
        }
    }
    struct Boom;
    impl Provider for Boom {
        fn kind(&self) -> &'static str {
            "boom"
        }
        fn name(&self) -> &'static str {
            "Boom"
        }
        fn fetch(&self) -> Option<Report> {
            panic!("boom")
        }
    }

    #[test]
    fn caches_keeps_last_good_and_survives_panics() {
        let tmp = tempfile::tempdir().unwrap();
        // The only test that touches the cache file; it sets the state dir for this process.
        unsafe { std::env::set_var("HERDR_PLUGIN_STATE_DIR", tmp.path()) };
        let good = Report::ok(
            "fake",
            "Fake",
            None,
            vec![Window::new("Week", 40.0, Some(util::now() + 999), Some(WEEK))],
            Source::Api,
        );
        let bad = Report::new("fake", "Fake", Status::Error).note("Usage API failed (500).");
        let fake = Fake {
            kind: "fake",
            calls: AtomicUsize::new(0),
            answers: Mutex::new(vec![Some(good), Some(bad)]),
        };
        let ps: [&dyn Provider; 1] = [&fake];
        assert_eq!(collect(&ps, false)[0].windows[0].percent, 40.0);
        collect(&ps, false);
        assert_eq!(fake.calls.load(Ordering::SeqCst), 1, "within TTL: no refetch");
        let r = &collect(&ps, true)[0];
        assert_eq!(
            (r.windows[0].percent, r.stale, r.note.as_deref()),
            (40.0, true, Some("Usage API failed (500)."))
        );
        let ps: [&dyn Provider; 1] = [&Boom];
        assert_eq!(collect(&ps, true)[0].status, Status::Error);
    }
}
