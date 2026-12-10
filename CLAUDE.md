# herdr-usage

herdr(터미널 0.9.5) 플러그인. herdr 기본 에이전트 24종의 사용 한도(% 사용, 초기화까지 남은 시간)를 보여 준다. Rust 단일 바이너리(ratatui TUI). 설계는 `docs/plans/`.

## 명령

- 테스트: `cargo test`
- 린트: `cargo clippy -- -D warnings`
- 포맷: `cargo fmt --check`
- 실제 실행: `cargo build --release && ./run.sh table --force` (네트워크·실계정 사용)

## 구조

- `src/providers/<kind>.rs` 공급자 하나 = 파일 하나, `Provider` trait 하나(감지·조회). 등록은 `providers::all()` (herdr 순서).
- `cache.rs` 병렬 수집·5분 캐시·마지막 성공값, `render.rs` 텍스트, `tui.rs` 화면, `sidebar.rs` 사이드바 값 보내기(매니페스트 `[[startup]]`·`[[events]]` 가 부른다).
- `run.sh` 는 `target/release/herdr-usage` 를 부른다. 이 맥 탭 바가 `sh …/run.sh line` 을 60초마다 부르므로 `run.sh` 와 `line` 출력 형식을 유지한다.
- 설치 훅은 바이너리를 `${XDG_STATE_HOME:-~/.local/state}/herdr/plugins/ryunae.herdr-usage/bin/herdr-usage` 에 심링크한다(설치 폴더는 업데이트마다 바뀜). 캐시(`cache.rs`)와 같은 상태 폴더다.
- 설치: `[[build]]` → `scripts/install.sh` (cargo 빌드, 없으면 `scripts/checksums.txt` 에 고정한 릴리스를 SHA-256 확인 후 받음). 릴리스 뒤 그 파일에 버전과 SHA256SUMS 를 적는다.

## 규칙

- 토큰 값은 출력·로그·캐시·테스트 픽스처에 넣지 않는다. 테스트는 가짜 값만.
- 토큰 갱신·자격 파일 쓰기 금지. 토큰을 갱신하는 CLI 명령(`letta usage` 등) 실행 금지. 묻는 창이 뜨는 키체인 항목(copilot-cli 등)은 존재만 본다.
- 사용자 설정 파일(`~/.claude/settings.json`, herdr `config.toml`) 자동 수정 금지.
- 사용량 창은 슬롯(primary/secondary)이 아니라 길이(7일)로 고른다.
- 작업판(engram)은 오케스트레이터가 맡는다.
