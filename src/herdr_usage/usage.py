"""Weekly usage for locally logged-in LLM CLIs (Claude Code, Codex, Grok), for herdr.

Security: tokens are only ever placed in in-process HTTP headers. They are never
printed, cached, logged or passed on a command line. Tokens are never refreshed
and credential files are never written (refreshing a CLI-owned token logs the CLI out).
"""

from __future__ import annotations

import base64
import glob
import json
import os
import re
import shutil
import subprocess
import sys
import time
import urllib.error
import urllib.request
from datetime import datetime
from zoneinfo import ZoneInfo, ZoneInfoNotFoundError

WEEK_S = 7 * 24 * 3600
TTL_S = 300
HOME = os.path.expanduser("~")


# ---------- small helpers ----------


def _read_json(path):
    try:
        with open(path, encoding="utf-8") as f:
            return json.load(f)
    except (OSError, ValueError):
        return None


def _iso_to_epoch(s):
    if not s:
        return None
    try:
        return datetime.fromisoformat(s).timestamp()
    except ValueError:
        return None


def _http_json(url, headers, timeout=8):
    """GET url -> (status, json|None). Never raises for HTTP/network errors."""
    req = urllib.request.Request(url, headers={"Accept": "application/json", **headers})
    try:
        with urllib.request.urlopen(req, timeout=timeout) as r:
            return r.status, json.load(r)
    except urllib.error.HTTPError as e:
        return e.code, None
    except (urllib.error.URLError, OSError, ValueError):
        return 0, None


def _result(
    provider, account=None, percent=None, resets_at=None, source=None, label="주간", error=None, observed_at=None
):
    return {
        "provider": provider,
        "account": account,
        "percent": percent,
        "resets_at": resets_at,
        "label": label,
        "source": source,
        "error": error,
        "observed_at": observed_at or time.time(),
        "stale": False,
    }


def _http_error(name, status):
    if status in (401, 403):
        return f"토큰 만료 — {name} 를 한 번 실행하면 갱신됩니다"
    if status == 429:
        return "요청 제한(429)"
    return f"API 실패({status or '연결 안 됨'})"


def pick_weekly(windows):
    """windows: [(window_seconds, used_percent, reset_epoch)]. Pick the ~7-day one by length, not slot."""
    for secs, pct, reset in windows:
        if secs and abs(secs - WEEK_S) <= 3 * 3600:
            if reset and reset < time.time():
                return 0.0, reset  # window already rolled over since this was recorded
            return float(pct), reset
    return None


# ---------- Claude ----------


def claude_account():
    acc = (_read_json(os.path.join(HOME, ".claude.json")) or {}).get("oauthAccount") or {}
    return acc.get("emailAddress")


def _claude_token():
    try:
        raw = subprocess.run(
            ["security", "find-generic-password", "-s", "Claude Code-credentials", "-w"],
            check=False,
            capture_output=True,
            text=True,
            timeout=5,
        ).stdout
        creds = json.loads(raw) if raw.strip() else None
    except (OSError, ValueError, subprocess.SubprocessError):
        creds = None
    if not creds:
        cfg = os.environ.get("CLAUDE_CONFIG_DIR") or os.path.join(HOME, ".claude")
        creds = _read_json(os.path.join(cfg, ".credentials.json"))
    return ((creds or {}).get("claudeAiOauth") or {}).get("accessToken")


def parse_claude_usage(body):
    sd = (body or {}).get("seven_day") or {}
    if sd.get("utilization") is None:
        return None
    return float(sd["utilization"]), _iso_to_epoch(sd.get("resets_at"))


def claude_local():
    cache = (_read_json(os.path.join(HOME, ".claude.json")) or {}).get("cachedUsageUtilization") or {}
    got = parse_claude_usage(cache.get("utilization"))
    if not got:
        return None
    pct, reset = got
    if reset and reset < time.time():
        pct = 0.0
    observed = cache["fetchedAtMs"] / 1000 if cache.get("fetchedAtMs") else None
    return _result("Claude", claude_account(), pct, reset, "로컬", observed_at=observed)


_MONTHS = {
    m: i for i, m in enumerate(["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"], 1)
}
_CLI_WEEK = re.compile(
    r"Current week \(all models\):\s*(\d+(?:\.\d+)?)% used"
    r"(?:\s*\S\s*resets (\w{3}) (\d{1,2})(?: at (\d{1,2})(?::(\d{2}))?\s*(am|pm))?(?: \(([^)]+)\))?)?"
)


def parse_claude_cli(text, now=None):
    """Parse `claude -p /usage` text, e.g. 'Current week (all models): 1% used · resets Dec 15 at 8am (Asia/Seoul)'."""
    m = _CLI_WEEK.search(text or "")
    if not m:
        return None
    pct, mon, day, hour, minute, ampm, tz = m.groups()
    reset = None
    if mon in _MONTHS:
        h = int(hour or 0) % 12 + (12 if ampm == "pm" else 0)
        try:
            zone = ZoneInfo(tz) if tz else None
        except (ZoneInfoNotFoundError, ValueError):
            zone = None
        now_dt = datetime.fromtimestamp(now or time.time(), zone)
        dt = now_dt.replace(month=_MONTHS[mon], day=int(day), hour=h, minute=int(minute or 0), second=0, microsecond=0)
        if dt.timestamp() < now_dt.timestamp() - 86400:  # text has no year: a date far in the past means next year
            dt = dt.replace(year=dt.year + 1)
        reset = dt.timestamp()
    return float(pct), reset


def _claude_bin():
    for path in (
        shutil.which("claude"),
        os.path.join(HOME, ".local", "bin", "claude"),
        os.path.join(HOME, ".claude", "local", "claude"),
    ):
        if path and os.access(path, os.X_OK):
            return path
    return None


def claude_cli(account):
    """Ask the CLI itself: it owns (and refreshes) its login. ~5s, so only used as a fallback."""
    exe = _claude_bin()
    if not exe:
        return None
    try:
        out = subprocess.run(
            [exe, "-p", "/usage"], check=False, capture_output=True, text=True, timeout=45, stdin=subprocess.DEVNULL
        ).stdout
    except (OSError, subprocess.SubprocessError):
        return None
    got = parse_claude_cli(out)
    return _result("Claude", account, got[0], got[1], "CLI") if got else None


def claude_fetch():
    account = claude_account()
    token = _claude_token()
    if not token and not account:
        return None  # not logged in
    status = None
    if token:
        status, body = _http_json(
            "https://api.anthropic.com/api/oauth/usage",
            {"Authorization": f"Bearer {token}", "anthropic-beta": "oauth-2025-04-20"},
        )
        got = parse_claude_usage(body) if status == 200 else None
        if got:
            return _result("Claude", account, got[0], got[1], "API")
    res = claude_local() or claude_cli(account)
    if res:
        return res
    return _result("Claude", account, error=_http_error("claude", status) if token else "사용량을 읽지 못했습니다")


# ---------- Codex ----------


def _codex_home():
    return os.environ.get("CODEX_HOME") or os.path.join(HOME, ".codex")


def _jwt_email(jwt):
    try:
        payload = jwt.split(".")[1]
        claims = json.loads(base64.urlsafe_b64decode(payload + "=" * (-len(payload) % 4)))
        return claims.get("email")
    except (IndexError, ValueError, AttributeError):
        return None


def parse_codex_api(body):
    rl = (body or {}).get("rate_limit") or {}
    wins = [
        (w.get("limit_window_seconds"), w.get("used_percent"), w.get("reset_at"))
        for w in (rl.get("primary_window"), rl.get("secondary_window"))
        if w
    ]
    return pick_weekly(wins)


def parse_codex_rate_limits(rl):
    wins = [
        ((w.get("window_minutes") or 0) * 60, w.get("used_percent"), w.get("resets_at"))
        for w in ((rl or {}).get("primary"), (rl or {}).get("secondary"))
        if w
    ]
    return pick_weekly(wins)


def codex_local(account=None):
    files = sorted(
        glob.glob(os.path.join(_codex_home(), "sessions", "**", "rollout-*.jsonl"), recursive=True),
        key=os.path.getmtime,
        reverse=True,
    )
    for path in files[:20]:
        try:
            with open(path, "rb") as f:
                f.seek(0, os.SEEK_END)
                f.seek(max(0, f.tell() - 512 * 1024))
                lines = f.read().decode("utf-8", "replace").splitlines()
        except OSError:
            continue
        for line in reversed(lines):
            if '"rate_limits"' not in line:
                continue
            try:
                ev = json.loads(line)
            except ValueError:
                continue
            payload = ev.get("payload") or {}
            got = parse_codex_rate_limits(payload.get("rate_limits"))
            if got:
                observed = _iso_to_epoch(ev.get("timestamp")) or os.path.getmtime(path)
                return _result("Codex", account, got[0], got[1], "로컬", observed_at=observed)
    return None


def codex_fetch():
    auth = _read_json(os.path.join(_codex_home(), "auth.json")) or {}
    tokens = auth.get("tokens") or {}
    if not tokens.get("access_token"):
        return None  # not logged in with ChatGPT
    account = _jwt_email(tokens.get("id_token"))
    status, body = _http_json(
        "https://chatgpt.com/backend-api/wham/usage",
        {
            "Authorization": f"Bearer {tokens['access_token']}",
            "ChatGPT-Account-Id": tokens.get("account_id") or "",
            "User-Agent": "herdr-usage",
        },
    )
    got = parse_codex_api(body) if status == 200 else None
    if got:
        return _result("Codex", account, got[0], got[1], "API")
    return codex_local(account) or _result("Codex", account, error=_http_error("codex", status))


# ---------- Grok ----------

_PERIOD_LABEL = {
    "USAGE_PERIOD_TYPE_WEEKLY": "주간",
    "USAGE_PERIOD_TYPE_MONTHLY": "월간",
    "USAGE_PERIOD_TYPE_DAILY": "일간",
}


def _grok_home():
    return os.environ.get("GROK_HOME") or os.path.join(HOME, ".grok")


def parse_grok_config(cfg):
    if not cfg or cfg.get("creditUsagePercent") is None:
        return None
    period = cfg.get("currentPeriod") or {}
    reset = _iso_to_epoch(period.get("end") or cfg.get("billingPeriodEnd"))
    label = _PERIOD_LABEL.get(period.get("type"), "기간")
    return float(cfg["creditUsagePercent"]), reset, label


def grok_local(account=None):
    path = os.path.join(_grok_home(), "logs", "unified.jsonl")
    try:
        with open(path, "rb") as f:
            f.seek(0, os.SEEK_END)
            f.seek(max(0, f.tell() - 4 * 1024 * 1024))
            lines = f.read().decode("utf-8", "replace").splitlines()
    except OSError:
        return None
    for line in reversed(lines):
        if "creditUsagePercent" not in line:
            continue
        try:
            ev = json.loads(line)
        except ValueError:
            continue
        got = parse_grok_config((ev.get("ctx") or {}).get("config"))
        if got:
            pct, reset, label = got
            if reset and reset < time.time():
                pct = 0.0
            return _result("Grok", account, pct, reset, "로컬", label, observed_at=_iso_to_epoch(ev.get("ts")))
    return None


def grok_fetch():
    auth = _read_json(os.path.join(_grok_home(), "auth.json")) or {}
    entries = [v for v in auth.values() if isinstance(v, dict) and v.get("key")]
    if not entries:
        return None  # not logged in
    entry = max(entries, key=lambda e: e.get("expires_at") or "")
    account = entry.get("email")
    # expires_at is not trusted to skip the call: the key was observed to keep working past it.
    status, body = _http_json(
        "https://cli-chat-proxy.grok.com/v1/billing?format=credits",
        {"Authorization": f"Bearer {entry['key']}", "x-xai-token-auth": "xai-grok-cli"},
    )
    got = parse_grok_config((body or {}).get("config")) if status == 200 else None
    if got:
        return _result("Grok", account, got[0], got[1], "API", got[2])
    return grok_local(account) or _result("Grok", account, error=_http_error("grok", status))


PROVIDERS = {"Claude": claude_fetch, "Codex": codex_fetch, "Grok": grok_fetch}


# ---------- cache ----------


def _cache_path():
    d = os.environ.get("HERDR_PLUGIN_STATE_DIR") or os.path.join(
        HOME, ".local", "state", "herdr", "plugins", "ryunae.herdr-usage"
    )
    os.makedirs(d, exist_ok=True)
    return os.path.join(d, "cache.json")


def collect(force=False):
    path = _cache_path()
    cache = _read_json(path) or {}
    now = time.time()
    out = []
    for name, fetch in PROVIDERS.items():
        entry = cache.get(name) or {}
        if force or now - entry.get("tried_at", 0) >= TTL_S:
            res = fetch()
            entry = {"tried_at": now, "result": res, "good": entry.get("good")}
            if res and res["percent"] is not None:
                entry["good"] = res
            cache[name] = entry
        res = entry.get("result")
        if res and res["percent"] is None and entry.get("good"):
            res = {**entry["good"], "stale": True, "error": res["error"]}
        if res:
            out.append(res)
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(cache, f, ensure_ascii=False)
    os.replace(tmp, path)
    return out


# ---------- output ----------


def fmt_dur(seconds):
    s = max(0, int(seconds))
    d, h, m = s // 86400, s % 86400 // 3600, s % 3600 // 60
    return f"{d}일 {h}시간" if d else (f"{h}시간 {m}분" if h else f"{m}분")


def fmt_left(reset, now=None):
    return fmt_dur(reset - (now or time.time())) if reset else ""


def fmt_line(results):
    parts = []
    for r in results:
        if r["percent"] is None:
            parts.append(f"{r['provider']} ?")
        else:
            mark = "~" if r["stale"] or r["source"] == "로컬" else ""
            parts.append(f"{r['provider']} {mark}{r['percent']:.0f}%")
    return " · ".join(parts) if parts else "로그인된 CLI 없음"


def _bar(pct, width=20):
    n = round(min(max(pct, 0), 100) / 100 * width)
    return "█" * n + "░" * (width - n)


def fmt_table(results, now=None):
    now = now or time.time()
    if not results:
        return "로그인된 CLI(Claude Code · Codex · Grok)를 찾지 못했습니다."
    rows = []
    for r in results:
        head = f"{r['provider']:<7}{r['account'] or ''}"
        if r["percent"] is None:
            rows.append(f"{head}\n  {r['error']}")
            continue
        reset = datetime.fromtimestamp(r["resets_at"]).strftime("%m/%d %H:%M") if r["resets_at"] else "?"
        src = r["source"]
        if r["source"] == "로컬" or r["stale"]:
            src += f", {fmt_dur(now - r['observed_at'])} 전 기록"
        note = f"  ({r['error']})" if r["error"] else ""
        rows.append(
            f"{head}\n  {r['label']} {_bar(r['percent'])} {r['percent']:5.1f}%"
            f"  초기화 {reset} ({fmt_left(r['resets_at'], now)} 뒤)  [{src}]{note}"
        )
    return "\n\n".join(rows)


def dashboard():
    force = False
    while True:
        results = collect(force)
        sys.stdout.write("\033[2J\033[H주간 사용량\n\n" + fmt_table(results) + "\n\n[r] 새로고침  [q] 닫기 ")
        sys.stdout.flush()
        try:
            key = input().strip().lower()
        except EOFError:
            return
        if key.startswith("q"):
            return
        force = True


def main(argv):
    cmd = argv[1] if len(argv) > 1 else "table"
    force = "--force" in argv
    if cmd == "line":
        print(fmt_line(collect(force)))
    elif cmd == "dashboard":
        dashboard()
    elif cmd == "table":
        print(fmt_table(collect(force)))
    else:
        print("usage: usage.py [table|line|dashboard] [--force]", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
