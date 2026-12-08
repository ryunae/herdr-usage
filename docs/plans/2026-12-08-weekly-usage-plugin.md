# herdr-usage 1차 계획: 로그인된 LLM CLI 주간 사용량을 herdr 안에서 보기

> **2026-12-08 갱신:** 구현 언어를 Rust 로 바꿨다. 아래 Python 관련 내용은 당시 기록이다. 현재 설계는 `2026-12-08-all-agents-rust.md`.

**작성:** [클로드코드] · 2026-12-08

## 목표

이 맥에 로그인된 Claude Code · Codex · Grok 계정을 저절로 찾아, 계정마다 **주간 한도 대비 사용 %** 와 **초기화 시각**을 herdr 안에서 보여 준다.

## 정한 것 (사용자 결정 2026-12-08)

- 데이터는 **벤더 사용량 API 우선, 실패하면 로컬 기록**. 이미 로그인된 토큰을 읽기 전용으로 쓴다.
- 작업판(engram)은 오케스트레이터가 맡는다. 이 저장소 작업은 판에 쓰지 않는다.

## 안전 규칙 (코드가 지킬 것)

- 토큰은 프로세스 안 HTTP 헤더에만 쓴다. 출력·로그·캐시·명령줄 인자에 넣지 않는다.
- **토큰을 갱신하지 않고 자격 파일에 쓰지 않는다.** 남이 가진 토큰을 갱신하면 원래 CLI가 로그아웃된다(CodexBar `CodexProviderDescriptor.swift` 주석과 같은 이유). 401이면 「CLI를 한 번 실행하세요」로 안내하고 로컬 기록으로 내린다.
- 사용자 설정 파일(`~/.claude/settings.json`, herdr `config.toml`)을 고치지 않는다. 탭 바 줄은 README 에 붙여 넣을 조각만 준다.

## 제공자별 방법 (코드 분석 + 이 맥 실측)

| 제공자 | 1순위 (API) | 폴백 (로컬) | 근거 |
|---|---|---|---|
| Claude | `GET api.anthropic.com/api/oauth/usage`, `Authorization: Bearer`, `anthropic-beta: oauth-2025-04-20`. 토큰: 키체인 `Claude Code-credentials` → 없으면 `~/.claude/.credentials.json`, 필드 `claudeAiOauth.accessToken`. 주간: `seven_day.utilization`, `seven_day.resets_at`(ISO) | `~/.claude.json` `cachedUsageUtilization.utilization.seven_day` + `fetchedAtMs` → 없으면 `claude -p /usage` 출력의 `Current week (all models): N% used · resets …` (약 5초, CLI 가 자기 로그인으로 처리) | kwanwooi25 `lib/limits.js`, pinkpixel `claude/local_usage.rs`, CodexBar, senna `claudejson.go` |
| Codex | `GET chatgpt.com/backend-api/wham/usage`, Bearer + `ChatGPT-Account-Id`. 토큰: `$CODEX_HOME/auth.json` `tokens.access_token`·`tokens.account_id`. 주간: `rate_limit.*_window` 중 `limit_window_seconds == 604800` 인 것의 `used_percent`·`reset_at`(epoch) | 최신 `sessions/**/rollout-*.jsonl` 의 `token_count` 줄 `rate_limits.{primary,secondary}` 중 `window_minutes == 10080`. `resets_at` 이 지났으면 0% | 실측: 이 계정은 주간 창이 primary. levi-qiao 테스트에도 같은 경우 있음 |
| Grok | `GET cli-chat-proxy.grok.com/v1/billing?format=credits`, Bearer + `x-xai-token-auth: xai-grok-cli`. 토큰: `~/.grok/auth.json` 항목의 `key`. 주간: `config.creditUsagePercent`, `config.currentPeriod.{type,end}` | **`~/.grok/logs/unified.jsonl`** 의 `billing: fetched credits config` 줄 `ctx.config` (API 와 같은 필드). 조사한 17개 저장소 어디에도 없던 로컬 원천 | levi-qiao `providers/grok.rs`, CodexBar `GrokCreditsProxyFetcher.swift`, 이 맥 실측 |

창은 **슬롯이 아니라 길이로** 고른다(Codex 는 요금제마다 주간 창이 primary 일 때도, secondary 일 때도 있다). Grok 은 `currentPeriod.type` 이 WEEKLY 가 아니면 그 기간 이름(월간 등)을 그대로 붙여 보여 준다.

빼는 것: Gemini 는 주간 창이 없다(CodexBar: 모델별 24시간 창) — 1차에서 뺀다. Cursor·OpenCode 등도 1차 범위 밖.

## herdr 연결

herdr 0.9.5 플러그인 매니페스트(`herdr-plugin.toml`)에 다음만 둔다.

- `[[panes]] dashboard` (popup): 계정별 표. `r` 새로고침, `q` 닫기.
- `[[actions]] show`: 위 팝업을 연다. 키 바인딩은 사용자가 `[[keys.command]] type = "plugin_action"` 으로 건다.
- 한 줄 요약 `run.sh line`: 사용자가 `[ui] tab_bar_right` 의 `command` 항목으로 넣는다(herdr 가 주기적으로 실행 → 따로 데몬이 필요 없다).

다른 플러그인들이 쓰는 `pane report-metadata` 토큰 방식은 사이드바 `config.toml` 수정이 필요해 1차에서 뺀다.

## 캐시

`$HERDR_PLUGIN_STATE_DIR`(없으면 `~/.local/state/herdr-usage`)의 `cache.json`. 제공자별로 마지막 시도 시각과 마지막 성공값을 둔다. 5분 안에는 다시 부르지 않는다(실패도 5분 쉼 → 429 방지, kwanwooi25 방식). 실패하면 마지막 성공값을 「오래됨」 표시와 함께 보여 준다. 캐시에는 숫자·시각·계정 표시 이름만 둔다.

## 구조

Python 3.11+ 표준 라이브러리만 쓴다(런타임 의존성 없음).

```
herdr-plugin.toml
run.sh                      # python3 src/herdr_usage/usage.py "$@"
src/herdr_usage/usage.py    # 제공자 3개 + 캐시 + 출력
tests/test_usage.py         # 파싱·창 고르기·포맷 (가짜 값)
```

## 단계

1. 뼈대: CLAUDE.md/AGENTS.md, .gitignore, pyproject(ruff·pytest).
2. 파서와 창 고르기 + 테스트.
3. 가져오기(API·로컬) + 캐시.
4. 출력(`line`, `table`, `dashboard`) + 매니페스트 + `herdr plugin link` 로 실제 확인.
5. README(설치·탭 바 조각).

## 구현 중 확인한 것 (2026-12-08)

- 이 맥의 키체인 `Claude Code-credentials*` 항목 74개 중 살아 있는 토큰은 0개였다(73개 빈 값, 1개 만료). 그래서 Claude API 경로는 지금 이 맥에서는 401 또는 토큰 없음이 되고, `claude -p /usage` 폴백을 넣었다. 이 명령을 한 번 돌리면 Claude Code 가 `~/.claude.json` 에 `cachedUsageUtilization` 을 써 두어, 다음부터는 로컬 경로로 즉시 읽힌다.
- Codex 실측: 이 계정은 주간 창이 `primary_window`(604800초)에 있고 secondary 는 비어 있다.
- Grok 실측: `expires_at` 이 지난 key 로도 200이 왔다. 만료 시각으로 미리 건너뛰지 않는다.
- senna-lang `app/` 레이아웃은 herdr 데스크톱 앱 전용이라 이 맥(터미널 herdr 만 있음)에는 맞지 않아 쓰지 않았다(사용자 결정: 우리 플러그인 마무리).
