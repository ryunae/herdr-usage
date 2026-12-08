# herdr-usage 2차 계획: 에이전트 24종 + Rust TUI

**작성:** [클로드코드] · 2026-12-08 · 브랜치 `claude/all-agents-tui`

## 목표와 결정

- herdr 0.9.5 의 기본 에이전트 kind 24종을 모두 표시한다(`herdr agent start --help` 의 `--kind` 목록).
- 언어를 Python 에서 **Rust** 로 바꾼다(사용자 결정 2026-12-08). cargo 단일 바이너리 `herdr-usage`, TUI 는 ratatui + crossterm, HTTP 는 ureq(비동기 런타임 없음).
- 공급자 하나 = 모듈 하나(`src/providers/<kind>.rs`), trait 하나(`Provider`)로 감지와 조회를 한다.
- 한도 경로가 없는 에이전트는 「logged in · no limit info」로 표시한다.
- 공개 플러그인. README·화면 문구는 영어. MIT.

### 차별점 (senna-lang/herdr-agent-usage 대비, 사용자 결정)

1. herdr 기본 에이전트 24종을 전부 표시한다.
2. 런타임 없는 단일 Rust 바이너리라 시작이 빠르다. 설치 때 cargo 가 없으면 미리 빌드한 바이너리를 받는다.
3. Claude 를 statusLine 설정 없이 읽는다(API → `~/.claude.json` 캐시 → `claude -p /usage`).

senna 는 MIT 다. 한도 읽는 방법은 참고하되 코드는 베끼지 않는다. 참고한 곳은 README 에 출처를 적는다.

## 안전 규칙

- 자격 값은 감지와 프로세스 안 HTTP 헤더에만 쓴다. 출력·로그·캐시·명령줄 인자·커밋에 넣지 않는다.
- 토큰을 갱신하지 않고 자격 파일에 쓰지 않는다(남의 토큰을 갱신하면 그 CLI 가 로그아웃된다). 만료되면 「Login expired. Run `<cli>` once」로 안내한다.
- 토큰을 스스로 갱신하는 CLI 명령(`letta usage` 등)은 부르지 않는다.
- 사용자 설정 파일(`~/.claude/settings.json`, herdr `config.toml` 등)을 고치지 않는다.
- 응답에 키·결제정보가 같이 오는 API(muse)는 필요한 필드만 읽고 나머지는 버린다.

## 24종 조사 결과

「실기기」: 이 맥에서 파일·실행 파일을 직접 확인했으면 ✅, 문서·소스로만 조사했으면 「미확인」.
참고 코드 약칭: **CB** = steipete/CodexBar `Sources/CodexBarCore/Providers/`, **levi** = levi-qiao/herdr-agent-usage `src/providers/`, **senna** = senna-lang/herdr-agent-usage `internal/providers/`.

| kind | 실행 파일 | 로그인 감지 (경로 · 필드 이름) | 한도 경로 | 창 | 실기기 | 근거 |
|---|---|---|---|---|---|---|
| pi | `pi` | `~/.pi/agent/auth.json` 항목별 `type`(oauth/api_key) | 없음 (pi 자체 한도 없음) | — | 폴더만 ✅, 실행 파일 없음 | CB `Pi/PiProviderDescriptor.swift:66-72` |
| claude | `claude` | 키체인 `Claude Code-credentials` → `claudeAiOauth.accessToken`, 또는 `~/.claude/.credentials.json`; 계정 `~/.claude.json` `oauthAccount.emailAddress` | API `GET api.anthropic.com/api/oauth/usage` (`anthropic-beta: oauth-2025-04-20`) → `~/.claude.json` `cachedUsageUtilization` → `claude -p /usage` 텍스트 | 5h, 주간, 모델별 주간 | ✅ (키체인 토큰 비어 있음 → CLI·캐시 경로로 읽힘) | 1차 계획, CB `ClaudeOAuthUsageFetcher.swift` |
| codex | `codex` | `$CODEX_HOME/auth.json` `tokens.access_token`·`account_id`, 계정은 `id_token` 의 `email` 클레임 | API `GET chatgpt.com/backend-api/wham/usage` → rollout `rate_limits` | 5h, 주간 (슬롯이 아니라 길이로 고름) | ✅ | 1차 계획 |
| gemini | `gemini` | `~/.gemini/oauth_creds.json` `access_token`·`expiry_date`(ms); `settings.json` `security.auth.selectedType`; env `GEMINI_API_KEY` | 비공식 `POST cloudcode-pa.googleapis.com/v1internal:loadCodeAssist` → `:retrieveUserQuota` `buckets[].{modelId,remainingFraction,resetTime}`. 토큰 수명 약 1시간이라 만료면 안내만 | 일간(모델별) | 미확인 | CB `Gemini/GeminiStatusProbe.swift:189-191,336-360,943-1000` |
| cursor | `cursor-agent` | 키체인 `cursor-access-token`(계정 `cursor-user`); `~/.cursor/cli-config.json` `authInfo.email` | 비공식 `POST api2.cursor.sh/aiserver.v1.DashboardService/GetCurrentPeriodUsage` `{}` (`Connect-Protocol-Version: 1`) → `planUsage.totalPercentUsed`, `billingCycleEnd`(ms 문자열) | 월간 | ✅ (200, 확인창 없음) | levi `cursor.rs:24-33,150-262` |
| devin | `devin` | `~/.local/share/devin/credentials.toml` `windsurf_api_key`(+`api_server_url`) | 비공식 `POST {server.codeium.com}/exa.seat_management_pb.SeatManagementService/GetUserStatus` → `userStatus.planStatus.{daily,weekly}QuotaRemainingPercent`, `…QuotaResetAtUnix` | 일간, 주간 | 미확인 (`~/.config/devin/skills` 만 있음) | levi `devin.rs:44-45,95-111,485-560` |
| agy | `agy` | 키체인 `gemini`(계정 `antigravity`) 또는 `~/.gemini/antigravity-cli/antigravity-oauth-token` | CLI `agy usage --json` → `command.data.groups[].buckets[].{id,remaining_fraction,reset_time,window}` (실기기 snake_case; 쓰지 않는 버킷은 reset_time 이 1970 → 시각 없음 처리) (CLI 가 자기 로그인 처리) | 5h, 주간 | ✅ (4.2초, JSON) | CB `Antigravity/AntigravityQuotaSummaryParser.swift:32-44,130-152`, levi `agy.rs:13-17` |
| cline | `cline` | `~/.cline/data/settings/providers.json` `providers.cline.settings.auth.accessToken`(앞에 `workos:`); env `CLINE_API_KEY` | `GET api.cline.bot/api/v1/users/me/plan/usage-limits` → `data.limits[].{type,percentUsed,resetsAt}` | 5h, 주간, 월간 | 미확인 | CB `Resources/Plugins/clinepass.js:36-120` |
| omp | `omp` | `~/.omp/agent/agent.db` `auth_credentials`(`data` 열은 읽지 않음) | 로컬 SQLite `usage_history`(읽기 전용) `limit_id, label, used_fraction, resets_at(ms), recorded_at` — 네트워크 없음 | 계정·한도별 | 미확인 | senna `omp/usagehistory.go:24-105` |
| mastracode | `mastracode` | `~/Library/Application Support/mastracode/auth.json` (필드 미공개); env 키 | 없음 (`/cost` 는 토큰·비용만) | — | 미확인 | code.mastra.ai/configuration |
| opencode | `opencode` | `~/.local/share/opencode/auth.json` 항목별 `type`(oauth/api) | OpenCode Go 구독만: 비공식 `GET opencode.ai/zen/go/v1/usage` (키 `auth.json["opencode-go"].key`) → `usage.{rolling,weekly,monthly}.{percent,resetInSec}` | 5h, 주간, 월간 | 미확인 (설정 폴더만) | levi `opencode_go.rs:30-46,189-202` |
| copilot | `copilot` | env `COPILOT_GITHUB_TOKEN`/`GH_TOKEN`/`GITHUB_TOKEN`; 키체인 `copilot-cli`(값 읽기는 macOS 확인창이 떠서 존재만 봄); `~/.copilot/config.json` `loggedInUsers` | 비공식 `GET api.github.com/copilot_internal/user` → `quota_snapshots.premium_interactions.percent_remaining`, `quota_reset_date` (env 토큰이 있을 때만) | 월간 | 미확인 | CB `Copilot/CopilotUsageFetcher.swift:59-101` |
| kimi | `kimi` | `~/.kimi-code/credentials/*.json` `access_token`, `expires_at`(초); env `KIMI_CODE_API_KEY` | 비공식 `GET api.kimi.com/coding/v1/usages` → `usage.{limit,used,resetTime}`(주간), `limits[].{window,detail}`(5h). 토큰 수명 약 15분 | 5h, 주간 | 미확인 | CB `Kimi/KimiUsageFetcher.swift:51-56`, `KimiModels.swift:140-225` |
| kiro | `kiro-cli` | `~/Library/Application Support/kiro-cli/data.sqlite3` `auth_kv` 키 `kirocli:odic:token`/`kirocli:social:token` 의 `access_token` | 비공식 `POST codewhisperer.us-east-1.amazonaws.com/` (`X-Amz-Target: AmazonCodeWhispererService.GetUsageLimits`) → `usageBreakdownList[resourceType=CREDIT].{currentUsageWithPrecision,usageLimitWithPrecision,nextDateReset}` | 월간 크레딧 | 미확인 | CB `Kiro/KiroUsageLimitsAPI.swift:97-103,160-170,226-245,395-430` |
| droid | `droid` | `~/.factory/auth.v2.file`·`auth.v2.key`·`auth.encrypted` 존재(암호화, 안 읽음); env `FACTORY_API_KEY` | `FACTORY_API_KEY` 가 있을 때만: 비공식 `GET api.factory.ai/api/billing/limits` → `limits.standard.{fiveHour,weekly,monthly}.{usedPercent,windowEnd}` | 5h, 주간, 월간 | 미확인 | CB `Factory/FactoryStatusProbe.swift:181-260,1058-1171` |
| amp | `amp` | `amp usage` 출력의 `Signed in as`; env `AMP_API_KEY` | CLI `amp usage` 텍스트: `N% remaining today`, `Amp Free: $X/$Y remaining` | 일간 / 크레딧 | 미확인 | CB `Amp/AmpCLIProbe.swift:7-45`, `AmpUsageParser.swift:20-60` |
| grok | `grok` | `~/.grok/auth.json` 항목의 `key`, 계정 `email` | API `GET cli-chat-proxy.grok.com/v1/billing?format=credits` (`x-xai-token-auth: xai-grok-cli`) → `~/.grok/logs/unified.jsonl` 의 billing 기록 | 주간(기간 종류는 응답이 정함) | ✅ | 1차 계획 |
| hermes | `hermes` | `~/.hermes/auth.json` `active_provider`, `credential_pool.<provider>[].auth_type` | 자체 한도 없음. 실제 사용량은 쓰는 공급자 몫 → 「uses <provider>」 안내 | — | ✅ (active_provider = openai-codex) | senna `hermes/resolve.go:89-119` |
| kilo | `kilo` | `~/.local/share/kilo/auth.json` `kilo.type == "oauth"`, `kilo.access`; env `KILO_API_KEY` | 비공식 `GET api.kilo.ai/api/trpc/kiloPass.getState?batch=1&input={"0":null}` → `[0].result.data.json.subscription` 사용 USD / (기본+보너스 크레딧), `nextBillingAt` | 월간 | 미확인 | levi `kilo.rs:1-66,128-160` |
| qodercli | `qodercli` | `~/.qoder` 존재; env `QODER_PERSONAL_ACCESS_TOKEN`. `/login` 토큰 저장 위치 미공개 | 없음 (웹 쿠키 API 뿐) | — | 미확인 | docs.qoder.com/cli/authentication |
| qwen | `qwen` | `~/.qwen/subscription_credentials.json` `tokens.access_token`; 옛 `oauth_creds.json`(무료 OAuth 2026-04-15 종료) | 없음 (402 응답 때만 알 수 있음) | — | 미확인 | QwenLM/qwen-code `subscription-session.ts:49-82` |
| letta | `letta` | 키체인 `letta-code`(계정 `letta-api-key`); `~/.letta/settings.json` `env.LETTA_API_KEY`; env `LETTA_API_KEY` | 잔액만 (`GET api.letta.com/v1/metadata/balance`, % 없음). `letta usage` 는 토큰을 갱신하므로 부르지 않음 | — | 미확인 | letta-code `metadata.ts`, `client.ts:177-201` |
| maki | `maki` | `~/.local/state/maki/auth/<provider>.json` `access`/`api_key` | 없음 (빌린 공급자 구독) | — | 미확인 | tontinton/maki `maki-storage/src/auth.rs` |
| muse | `muse` | `~/.config/muse/auth.json` `providers.meta.mechanism`(oauth), `access_token`(파일 저장일 때) | 비공식 `POST api.meta.ai/muse-code/key` (`x-api-version: 1.0.0`) → `subs_usage.window`(5h), `subs_usage.weekly` `{used_percent,resets_at}`. 키체인 저장이면 확인창 때문에 안 읽음 | 5h, 주간 | 미확인 | levi `muse.rs:58,170-179,1104-1180` |

### 구현 범위 정리

- **한도까지 읽음(17):** claude, codex, grok, cursor, agy, gemini, devin, cline, omp, opencode(Go 구독), copilot(env 토큰), kimi, kiro, droid(API 키), amp, kilo, muse.
- **로그인만(7):** pi, mastracode, hermes, qodercli, qwen, letta, maki.
- 한 번도 실기기에서 돌려 보지 못한 공급자는 README 지원 표에 「unverified」로 표시한다.

## 구조

```
Cargo.toml
src/main.rs            # 명령: tui(기본) | table | line | json, --force
src/model.rs           # Status, Window, Report
src/util.rs            # 경로, JSON, HTTP(ureq), 키체인, 하위 프로세스 타임아웃, JWT 클레임
src/cache.rs           # 병렬 수집(std::thread::scope) + 5분 캐시 + 마지막 성공값
src/render.rs          # 한 줄·표·행 텍스트(폭 맞춤)
src/tui.rs             # ratatui 화면
src/providers/mod.rs   # trait Provider + 등록 목록(herdr kind 순서)
src/providers/<kind>.rs × 24
scripts/install.sh     # [[build]] 훅: cargo 빌드, 없으면 릴리스 바이너리 + SHA256 확인
scripts/release-checksums.txt
.github/workflows/release.yml  # 태그 때 macOS/Linux × arm64/amd64 빌드
.github/workflows/ci.yml       # fmt, clippy, test
```

### 화면(TUI)

에이전트마다 한 줄: 이름 · 주간(없으면 가장 긴 창) % 막대 · % · 초기화까지 남은 시간 · 상태(OK / Not logged in / No limit info / Error). 키: `r` 새로고침, `q` 닫기, `↑↓`(`k`/`j`) 이동, `Enter` 상세(모든 창·계정·출처·메모), `Esc`/`←` 돌아가기. 좁은 창이면 막대→남은 시간 순으로 빠진다. `NO_COLOR` 나 색 없는 터미널에서는 반전 표시만 쓴다. `TERM=dumb` 이거나 터미널이 아니면 표를 출력한다.

## 단계

1. 이 문서(조사 결과).
2. Rust 코어(model·util·cache·render) + 기존 3개(claude·codex·grok) 이전 + 테스트 이전.
3. 나머지 21개 공급자(조사 표 기준) + 고정 응답 테스트.
4. TUI.
5. 설치(`[[build]]`, install.sh), 릴리스·CI 워크플로.
6. Python 코드 git 삭제, README(영어, 지원 표, senna 비교·출처, 개인정보), LICENSE(MIT), CLAUDE.md 「명령」 갱신.
7. `cargo test`, `cargo clippy -- -D warnings`, `cargo fmt --check`, herdr 에서 실제로 띄워 보기, push, PR.
