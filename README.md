# herdr-usage

이 맥에 로그인된 **Claude Code · Codex · Grok** 계정의 **주간 사용량(한도 대비 %)과 초기화 시각**을 herdr 안에서 보여 주는 플러그인. Python 3.11+ 표준 라이브러리만 쓴다.

```
Claude ~1% · Codex 15% · Grok 55%
```

## 설치

```sh
herdr plugin link ~/Documents/Dev/herdr-usage
herdr plugin action invoke ryunae.herdr-usage.show   # 팝업 표 (r 새로고침, q 닫기)
```

단축키(선택): herdr `config.toml`

```toml
[[keys.command]]
key = "prefix+u"
type = "plugin_action"
command = "ryunae.herdr-usage.show"
description = "LLM weekly usage"
```

탭 바 오른쪽 한 줄(선택): herdr `config.toml` 의 `[ui]`

```toml
tab_bar_right = [
  { type = "command", command = "sh ~/Documents/Dev/herdr-usage/run.sh line", interval_seconds = 60, timeout_seconds = 60 },
]
```

`~` 표시는 API 가 아닌 로컬 기록이나 오래된 값이라는 뜻이다.

## 어디서 읽나

| 제공자 | 1순위 | 폴백 |
|---|---|---|
| Claude | `api.anthropic.com/api/oauth/usage` (키체인 `Claude Code-credentials` 토큰) | `~/.claude.json` `cachedUsageUtilization` → `claude -p /usage` 출력 |
| Codex | `chatgpt.com/backend-api/wham/usage` (`~/.codex/auth.json`) | 최신 `~/.codex/sessions/**/rollout-*.jsonl` 의 `rate_limits` |
| Grok | `cli-chat-proxy.grok.com/v1/billing?format=credits` (`~/.grok/auth.json`) | `~/.grok/logs/unified.jsonl` 의 billing 기록 |

- 토큰은 HTTP 헤더에만 쓰고, 출력·캐시·로그에 남기지 않는다. **토큰을 갱신하거나 자격 파일에 쓰지 않는다**(갱신하면 원래 CLI 가 로그아웃될 수 있다).
- 결과는 5분 캐시한다(`~/.local/state/herdr/plugins/ryunae.herdr-usage/cache.json`, 숫자·시각·계정 이름만). 실패해도 5분 쉬고, 마지막 성공값을 보여 준다.
- 사용자 설정 파일(`~/.claude/settings.json`, herdr `config.toml`)은 건드리지 않는다.

## 개발

```sh
uv sync
uv run pytest -q
uv run ruff check . && uv run ruff format --check .
./run.sh table --force   # 직접 실행
```

설계와 근거: `docs/plans/2026-12-08-weekly-usage-plugin.md`
