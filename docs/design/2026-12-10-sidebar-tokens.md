# 사이드바 에이전트 줄에 사용량·모델·이포트 표시

**작성:** [클로드코드] · 2026-12-10 · 작업판 #6214 · 목표 버전 v0.2.0

## 왜

지금은 탭 바 한 줄과 팝업으로만 사용량을 본다. herdr 사이드바의 에이전트 줄에 그 칸의
사용량, 모델, 이포트가 같이 보이면 어느 칸이 무엇으로 돌고 얼마나 썼는지 한눈에 보인다.

herdr 플러그인 26개를 조사하니 늘 보여 주는 숫자(사용량, git, PR, CPU)는 모두 사이드바 값을
쓴다. 사용량 플러그인 둘(senna, levi)도 사이드바에 넣는다. 탭 바로 보여 주는 건 우리뿐이다.

## 보이는 모습 (두 줄 구성, 기본 예시)

```
● Engram · Note
  claude · opus-5.5 · max · 54%
○ Engram · Note
  grok · 90%
```

줄 수는 지금과 같다(두 줄). herdr 문서에는 사이드바가 높이를 넘칠 때 어떻게 되는지 적혀
있지 않아서, 줄 수를 늘리지 않는 구성을 기본으로 한다.

## herdr 가 주는 것 (0.9.5 문서로 확인)

- 사이드바에 새 구역을 넣는 길은 없다. 있는 줄에 내가 정한 이름의 값(`$name`)을 끼울 수 있다.
- 값은 `herdr pane report-metadata <칸> --source ID --token 이름=값 [--ttl-ms N]` 으로 보낸다.
  값은 80자까지, 빈 값은 그 이름을 지운다. 한 칸에 보내는 곳(source)은 평생 32개까지라 ID 를 고정한다.
- 플러그인은 값만 보내고, 줄 구성과 색은 사용자 설정(`[ui.sidebar.agents]`)이 정한다.
- 색 규칙의 크기 비교(`gt`/`lt`)는 순수 숫자만 맞는다. `90%` 는 안 맞는다.
- `[[startup]]` 은 한 번 돌고 끝나는 명령이다. 계속 떠 있는 프로그램은 두지 말라고 적혀 있다.
- 값은 herdr 를 완전히 껐다 켜면 사라진다.

## 설계

### 1. 새 명령 `herdr-usage sidebar`

1. 사용량을 모은다. 지금 있는 5분 캐시를 그대로 쓴다.
2. `herdr pane list` 로 칸 목록을 받는다(`HERDR_BIN_PATH` 가 있으면 그것, 없으면 `herdr`).
3. 에이전트가 떠 있는 칸마다 값을 보낸다. source 는 `ryunae.herdr-usage` 로 고정한다.
4. 값마다 10분 뒤 사라지게 한다(`--ttl-ms`). 플러그인이 멈추면 옛 숫자가 남지 않는다.

herdr 밖에서 돌리거나 `herdr` 를 못 찾으면 아무것도 하지 않고 이유를 한 줄 찍는다.

### 2. 보내는 값

| 이름 | 예 | 뜻 |
|---|---|---|
| `usage` | `54%` | 그 에이전트의 대표 사용량. 오래된 숫자면 `~54%` |
| `usage_low` / `usage_mid` / `usage_high` | `54%` | 같은 숫자를 구간별 이름으로. 셋 중 하나만 값이 있다 |
| `model` | `opus-5.5` | 그 칸 세션이 마지막으로 쓴 모델, 짧게 줄인 이름 |
| `effort` | `max` | 그 칸 세션의 이포트 (`medium` 은 `med`) |

- 구간: 50 미만 low, 50 이상 80 미만 mid, 80 이상 high. 색은 사용자가 구간 이름마다 입힌다
  (다른 플러그인들과 같은 방식).
- 색을 안 쓰는 사람은 `usage` 하나만 줄에 넣으면 된다.
- 사용량이 없는 에이전트(한도 정보 없음, 로그아웃)는 `usage` 계열을 보내지 않는다.
- Cursor 와 Grok Build 가 한 요금제면 Cursor 칸에도 Grok 줄의 숫자를 보낸다.

### 3. 모델과 이포트를 읽는 곳

herdr 가 칸마다 에이전트 세션 번호를 알려 준다(`agent_session.value`). 그 번호로 기록 파일을 찾는다.

| 에이전트 | 파일 | 읽는 곳 | 확인 |
|---|---|---|---|
| Claude | `~/.claude/projects/*/<세션번호>.jsonl` | 마지막 assistant 줄의 `message.model`, 같은 줄의 `effort` | 이 맥에서 확인 |
| Codex | `~/.codex/sessions/**/rollout-*-<세션번호>.jsonl` | 마지막 `turn_context` 의 `payload.model`, `payload.effort` | 파일 모양은 확인, herdr 가 주는 번호와 파일 이름이 맞는지는 미확인 |
| Grok Build | `~/.grok/agent-host/sessions/<세션번호>/grok-session-model`, `grok-session-effort` | 모델은 첫 줄, 이포트는 마지막 줄 | 이 맥에서 확인 |
| Antigravity | `~/.gemini/antigravity-cli/settings.json` | `model` 값 `Gemini 4 Neon (Medium)` 을 이름과 이포트로 나눈다. 세션별이 아니라 전체 설정이다 | 이 맥에서 확인 |

- 파일은 끝에서 일정 크기만 읽는다(지금 있는 `util::tail_lines`).
- 못 읽으면 `model`, `effort` 를 안 보낸다. 그 칸은 사용량만 보인다.
- 모델 이름 줄이기: `claude-` 를 떼고 끝의 `-5-5` 를 `-5.5` 로, 날짜 꼬리(`-20261201`)는 뗀다.
  다른 에이전트는 이름 그대로 보낸다.

### 4. 언제 갱신하나

계속 떠 있는 프로그램 없이, herdr 가 불러 줄 때 돈다(senna 와 같은 방식).

| 때 | 매니페스트 |
|---|---|
| herdr 가 켜질 때 | `[[startup]]` |
| 에이전트 상태가 바뀔 때 | `[[events]] on = "pane.agent_status_changed"` |
| 칸을 옮겨 갈 때 | `[[events]] on = "pane.focused"` |

- 사용량은 5분 캐시라 자주 불려도 바깥 서비스는 5분에 한 번만 부른다.
- 캐시가 만료된 순간 여러 번 겹쳐 불리면 같은 서비스를 동시에 여러 번 부를 수 있다. 가져오기
  시작할 때 "시도한 시각"을 먼저 적어서 겹친 호출은 캐시만 쓰게 한다.
- 탭 바(`line`)는 그대로 둔다. 지금 안 띄운 에이전트까지 한 줄로 보이는 건 탭 바뿐이다.

### 5. 사용자 설정

플러그인은 사용자 설정 파일을 고치지 않는다(저장소 규칙). 대신:

- `herdr-usage sidebar --print-config` 가 붙여 넣을 설정을 찍는다.
- README 에 두 줄 구성을 기본 예시로, 세 줄 구성(막대 포함)을 선택 예시로 싣는다.

두 줄 구성 예시:

```toml
[ui.sidebar.agents]
rows = [
  ["state_icon", "workspace", "tab"],
  ["agent", "$model", "$effort",
   { token = "$usage_low", fg = "#a6e3a1" },
   { token = "$usage_mid", fg = "#f9e2af" },
   { token = "$usage_high", fg = "#f38ba8" }],
]
```

herdr 는 색을 `#RGB`/`#RRGGBB` 로만 받고, 값 사이에 ` · ` 를 넣는다(문서로 확인).

## 안 하는 것

- 사이드바 막대 그림: 두 줄 구성에는 자리가 없다. 세 줄 예시에서만 다룬다.
- 시간별 추이 그래프: 숫자를 쌓는 저장이 먼저 필요하다. 따로 판단한다.
- 사용자 설정 자동 쓰기.
- 접힌 사이드바: herdr 가 줄 구성을 펼친 사이드바에만 적용한다.

## 확인할 것 (만들면서)

1. 이 맥 herdr 설정에 두 줄 구성을 넣고 실제로 보이는지. 설정 변경은 사용자에게 먼저 묻는다.
2. 26칸 너비에서 `claude opus-5.5 max 54%` 가 잘리지 않는지.
3. 세 줄 구성에서 줄이 높이를 넘칠 때 herdr 가 어떻게 하는지. 결과를 README 에 적는다.
4. herdr 가 Codex 칸에 주는 세션 번호가 rollout 파일 이름과 맞는지.
5. 이벤트가 몰릴 때 겹친 호출이 서비스를 여러 번 부르지 않는지.

## 검사

- `cargo test`: 모델 이름 줄이기, 구간 나누기, 기록 파일에서 모델·이포트 읽기(예시 줄로).
- `cargo clippy -- -D warnings`, `cargo fmt --check`.
- 실제 herdr 에서 `herdr-usage sidebar` 를 돌려 사이드바에 값이 뜨는지 눈으로 확인.
