import json
import time
from datetime import datetime
from zoneinfo import ZoneInfo

from herdr_usage import usage as u

FUTURE = time.time() + 2 * 86400
PAST = time.time() - 60


def test_pick_weekly_by_length_not_slot():
    five_h = (5 * 3600, 80, FUTURE)
    week = (u.WEEK_S, 15, FUTURE)
    assert u.pick_weekly([week]) == (15.0, FUTURE)  # weekly alone in primary
    assert u.pick_weekly([five_h, week]) == (15.0, FUTURE)
    assert u.pick_weekly([five_h]) is None


def test_pick_weekly_rolled_over_is_zero():
    assert u.pick_weekly([(u.WEEK_S, 91, PAST)]) == (0.0, PAST)


def test_parse_codex_api_weekly_in_primary():
    body = {
        "rate_limit": {
            "primary_window": {"used_percent": 15, "limit_window_seconds": 604800, "reset_at": FUTURE},
            "secondary_window": None,
        }
    }
    assert u.parse_codex_api(body) == (15.0, FUTURE)


def test_parse_codex_rollout_rate_limits():
    rl = {
        "primary": {"used_percent": 40, "window_minutes": 300, "resets_at": FUTURE},
        "secondary": {"used_percent": 22, "window_minutes": 10080, "resets_at": FUTURE},
    }
    assert u.parse_codex_rate_limits(rl) == (22.0, FUTURE)


def test_parse_claude_usage():
    body = {
        "five_hour": {"utilization": 50, "resets_at": "2030-01-01T00:00:00Z"},
        "seven_day": {"utilization": 33.5, "resets_at": "2030-01-02T00:00:00+00:00"},
    }
    pct, reset = u.parse_claude_usage(body)
    assert pct == 33.5 and reset == u._iso_to_epoch("2030-01-02T00:00:00Z")
    assert u.parse_claude_usage({}) is None


def test_parse_grok_config_labels_period():
    cfg = {
        "creditUsagePercent": 55.0,
        "currentPeriod": {"type": "USAGE_PERIOD_TYPE_WEEKLY", "end": "2030-01-01T00:00:00+00:00"},
    }
    assert u.parse_grok_config(cfg)[0::2] == (55.0, "주간")
    cfg["currentPeriod"]["type"] = "USAGE_PERIOD_TYPE_MONTHLY"
    assert u.parse_grok_config(cfg)[2] == "월간"


def test_grok_local_reads_billing_log(tmp_path, monkeypatch):
    logs = tmp_path / "logs"
    logs.mkdir()
    line = {
        "ts": "2030-01-01T00:00:00Z",
        "msg": "billing: fetched credits config",
        "ctx": {
            "config": {
                "creditUsagePercent": 12.5,
                "currentPeriod": {"type": "USAGE_PERIOD_TYPE_WEEKLY", "end": "2099-01-01T00:00:00Z"},
            }
        },
    }
    (logs / "unified.jsonl").write_text('{"msg":"other"}\n' + json.dumps(line) + "\n")
    monkeypatch.setenv("GROK_HOME", str(tmp_path))
    r = u.grok_local("a@example.com")
    assert (r["percent"], r["label"], r["source"]) == (12.5, "주간", "로컬")


def test_codex_local_reads_latest_rollout(tmp_path, monkeypatch):
    d = tmp_path / "sessions" / "2030" / "01" / "01"
    d.mkdir(parents=True)
    ev = {
        "timestamp": "2030-01-01T00:00:00Z",
        "type": "event_msg",
        "payload": {
            "type": "token_count",
            "rate_limits": {"primary": {"used_percent": 9, "window_minutes": 10080, "resets_at": FUTURE}},
        },
    }
    (d / "rollout-x.jsonl").write_text(json.dumps(ev) + "\n")
    monkeypatch.setenv("CODEX_HOME", str(tmp_path))
    assert u.codex_local()["percent"] == 9.0


def test_collect_caches_and_keeps_last_good(tmp_path, monkeypatch):
    monkeypatch.setenv("HERDR_PLUGIN_STATE_DIR", str(tmp_path))
    calls = []
    answers = [u._result("X", percent=40.0, resets_at=FUTURE, source="API"), u._result("X", error="API 실패(500)")]
    monkeypatch.setattr(u, "PROVIDERS", {"X": lambda: calls.append(1) or answers[len(calls) - 1]})
    assert u.collect()[0]["percent"] == 40.0
    assert u.collect()[0]["percent"] == 40.0 and len(calls) == 1  # within TTL: no refetch
    r = u.collect(force=True)[0]
    assert (r["percent"], r["stale"], r["error"]) == (40.0, True, "API 실패(500)")


def test_formats():
    rs = [
        u._result("Codex", percent=15.0, resets_at=FUTURE, source="API"),
        u._result("Grok", percent=55.0, resets_at=FUTURE, source="로컬"),
        u._result("Claude", error="토큰 만료"),
    ]
    assert u.fmt_line(rs) == "Codex 15% · Grok ~55% · Claude ?"
    assert u.fmt_dur(2 * 86400 + 3 * 3600) == "2일 3시간"
    table = u.fmt_table(rs)
    assert "15.0%" in table and "토큰 만료" in table


def test_parse_claude_cli_text():
    text = (
        "You are currently using your subscription\n\n"
        "Current week (all models): 1% used · resets Dec 15 at 8am (Asia/Seoul)\n"
        "Current week (Fable): 0% used · resets Dec 15 at 8am (Asia/Seoul)\n"
    )
    now = datetime(2026, 12, 8, 10, 0, tzinfo=ZoneInfo("Asia/Seoul")).timestamp()
    pct, reset = u.parse_claude_cli(text, now)
    assert pct == 1.0
    assert reset == datetime(2026, 12, 15, 8, 0, tzinfo=ZoneInfo("Asia/Seoul")).timestamp()


def test_parse_claude_cli_year_rollover_and_pm():
    now = datetime(2026, 12, 30, 12, 0, tzinfo=ZoneInfo("Asia/Seoul")).timestamp()
    _, reset = u.parse_claude_cli("Current week (all models): 40% used · resets Jan 3 at 5:30pm (Asia/Seoul)", now)
    assert reset == datetime(2027, 1, 3, 17, 30, tzinfo=ZoneInfo("Asia/Seoul")).timestamp()
    assert u.parse_claude_cli("no usage here") is None
