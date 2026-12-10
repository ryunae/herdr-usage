//! Shared helpers. Credential values only ever flow into in-process HTTP headers or request
//! bodies: never printed, logged, cached or put on a command line. Nothing here writes
//! credential files or refreshes tokens.

use serde_json::Value;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

/// `$HOME/<rel>`.
pub fn home_path(rel: &str) -> PathBuf {
    home().join(rel)
}

/// An env var holding a directory, else `$HOME/<default_rel>`.
pub fn env_dir(var: &str, default_rel: &str) -> PathBuf {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_path(default_rel))
}

pub fn env_set(var: &str) -> bool {
    std::env::var_os(var).is_some_and(|v| !v.is_empty())
}

pub fn read_json(p: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()
}

/// Walk a dotted path ("a.b.0.c") through objects and arrays.
pub fn get<'a>(v: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.').try_fold(v, |cur, key| match key.parse::<usize>() {
        Ok(i) if cur.is_array() => cur.get(i),
        _ => cur.get(key),
    })
}

pub fn get_str<'a>(v: &'a Value, path: &str) -> Option<&'a str> {
    get(v, path)?.as_str().filter(|s| !s.is_empty())
}

/// A number, or a string holding one.
pub fn num(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())
}

pub fn get_num(v: &Value, path: &str) -> Option<f64> {
    num(get(v, path)?)
}

/// Non-empty value at a dotted path.
pub fn has(v: &Value, path: &str) -> bool {
    match get(v, path) {
        None | Some(Value::Null) => false,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Bool(b)) => *b,
        Some(_) => true,
    }
}

/// RFC 3339, or a bare date ("2026-01-01", read as UTC midnight).
pub fn iso_to_epoch(s: &str) -> Option<i64> {
    let s = s.trim();
    chrono::DateTime::parse_from_rfc3339(s).map(|d| d.timestamp()).ok().or_else(|| {
        chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
            .ok()?
            .and_hms_opt(0, 0, 0)
            .map(|d| d.and_utc().timestamp())
    })
}

/// Epoch seconds from seconds, milliseconds (auto-detected), numeric strings or RFC 3339.
/// Zero or earlier (an unused window's placeholder) is "no time".
pub fn epoch(v: &Value) -> Option<i64> {
    let t = match v.as_str().and_then(iso_to_epoch) {
        Some(t) => t,
        None => {
            let n = num(v)?;
            if n > 1e11 { (n / 1000.0) as i64 } else { n as i64 }
        }
    };
    (t > 0).then_some(t)
}

pub fn get_epoch(v: &Value, path: &str) -> Option<i64> {
    epoch(get(v, path)?)
}

/// First executable found on PATH or in common user bin directories.
pub fn which(names: &[&str]) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    for extra in [".local/bin", ".bun/bin", ".npm-global/bin", ".cargo/bin"] {
        dirs.push(home_path(extra));
    }
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    names.iter().find_map(|n| dirs.iter().map(|d| d.join(n)).find(|p| is_executable(p)))
}

fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

// ---------- HTTP ----------

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .http_status_as_error(false)
        .user_agent("herdr-usage")
        .build()
        .into()
}

/// (status, json). Status 0 means no connection. Never panics on network errors.
pub fn http_get(url: &str, headers: &[(&str, &str)]) -> (u16, Option<Value>) {
    let mut req = agent().get(url).header("Accept", "application/json");
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    match req.call() {
        Ok(mut r) => (r.status().as_u16(), r.body_mut().read_json::<Value>().ok()),
        Err(_) => (0, None),
    }
}

/// POST a JSON body. A `Content-Type` in `headers` overrides the default `application/json`.
pub fn http_post(url: &str, headers: &[(&str, &str)], body: &Value) -> (u16, Option<Value>) {
    let mut req = agent().post(url).header("Accept", "application/json");
    if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("content-type")) {
        req = req.header("Content-Type", "application/json");
    }
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    match req.send(body.to_string()) {
        Ok(mut r) => (r.status().as_u16(), r.body_mut().read_json::<Value>().ok()),
        Err(_) => (0, None),
    }
}

pub fn http_error(cli: &str, status: u16) -> String {
    match status {
        401 | 403 => format!("Login expired. Run `{cli}` once to refresh it."),
        429 => "Rate limited (429).".into(),
        0 => "Usage API unreachable.".into(),
        s => format!("Usage API failed ({s})."),
    }
}

// ---------- secrets ----------

/// Decode a JWT payload without verifying it, to read non-secret claims such as email.
pub fn jwt_claims(jwt: &str) -> Value {
    let Some(payload) = jwt.split('.').nth(1) else { return Value::Null };
    b64url_decode(payload)
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null)
}

fn b64url_decode(s: &str) -> Option<Vec<u8>> {
    let mut bits = 0u32;
    let mut n = 0;
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    for c in s.bytes().filter(|&c| c != b'=') {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return None,
        } as u32;
        bits = (bits << 6) | v;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
        }
    }
    Some(out)
}

/// Read a macOS Keychain generic password. The value stays in memory; the service name is
/// the only thing on the command line.
pub fn keychain(service: &str, account: Option<&str>) -> Option<String> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let mut args = vec!["find-generic-password", "-s", service];
    if let Some(a) = account {
        args.extend(["-a", a]);
    }
    args.push("-w");
    let out = run(Path::new("/usr/bin/security"), &args, Duration::from_secs(5)).ok()?;
    let v = out.trim().to_string();
    (!v.is_empty()).then_some(v)
}

/// Whether a Keychain item exists, without reading its value (no permission prompt).
pub fn keychain_exists(service: &str) -> bool {
    cfg!(target_os = "macos")
        && Command::new("/usr/bin/security")
            .args(["find-generic-password", "-s", service])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
}

// ---------- processes and files ----------

/// Run a command with stdin closed; stdout if it ends within the timeout, else a short reason.
/// `CLAUDE_CODE_OAUTH_TOKEN` is not passed on: with it set, `claude -p /usage` prints the
/// session's cost instead of the plan's limits (herdr inherits it from the shell that started it).
pub fn run(exe: &Path, args: &[&str], timeout: Duration) -> Result<String, String> {
    let mut child = Command::new(exe)
        .args(args)
        .env("NO_COLOR", "1")
        .env_remove("CLAUDE_CODE_OAUTH_TOKEN")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "could not start")?;
    let mut stdout = child.stdout.take().ok_or("could not start")?;
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stdout.read_to_string(&mut s);
        s
    });
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("timed out after {}s", timeout.as_secs()));
            }
        }
    }
    reader.join().map_err(|_| "could not read output".into())
}

/// Last lines of a file, reading at most `max_bytes` from its end.
pub fn tail_lines(p: &Path, max_bytes: u64) -> Vec<String> {
    let Ok(mut f) = std::fs::File::open(p) else { return vec![] };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    if f.seek(SeekFrom::Start(len.saturating_sub(max_bytes))).is_err() {
        return vec![];
    }
    let mut buf = Vec::new();
    let _ = f.read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).lines().map(str::to_string).collect()
}

pub fn mtime(p: &Path) -> i64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Files under `dir` (recursive) whose name matches `pred`.
pub fn walk(dir: &Path, pred: &dyn Fn(&str) -> bool, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, pred, out);
        } else if p.file_name().and_then(|n| n.to_str()).is_some_and(pred) {
            out.push(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn dotted_get_and_numbers() {
        let v = json!({"a": {"b": [{"c": "42.5"}]}, "e": ""});
        assert_eq!(get_num(&v, "a.b.0.c"), Some(42.5));
        assert!(!has(&v, "e") && !has(&v, "missing"));
    }

    #[test]
    fn epochs() {
        assert_eq!(epoch(&json!(1_700_000_000_000i64)), Some(1_700_000_000));
        assert_eq!(epoch(&json!("1700000000")), Some(1_700_000_000));
        assert_eq!(epoch(&json!(0)), None);
        assert_eq!(epoch(&json!("2023-11-14T22:13:20Z")), Some(1_700_000_000));
    }

    #[test]
    fn jwt_email() {
        // header.payload.signature with payload {"email":"a@example.com"}
        let jwt = "x.eyJlbWFpbCI6ImFAZXhhbXBsZS5jb20ifQ.y";
        assert_eq!(jwt_claims(jwt)["email"], "a@example.com");
    }

    #[test]
    fn run_times_out() {
        assert!(run(Path::new("/bin/sleep"), &["5"], Duration::from_millis(200)).is_err());
        assert_eq!(run(Path::new("/bin/echo"), &["hi"], Duration::from_secs(5)).as_deref(), Ok("hi\n"));
        // Holds whatever the parent has set: run the tests with CLAUDE_CODE_OAUTH_TOKEN=x to see it bite.
        let sh = run(
            Path::new("/bin/sh"),
            &["-c", "echo ${CLAUDE_CODE_OAUTH_TOKEN-unset}"],
            Duration::from_secs(5),
        );
        assert_eq!(sh.as_deref(), Ok("unset\n"));
    }
}
