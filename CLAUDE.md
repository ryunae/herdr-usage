# herdr-usage

herdr(터미널 0.9.5) 플러그인. 로그인된 LLM CLI 의 주간 사용량을 보여 준다. 설계는 `docs/plans/`.

## 명령

- 테스트: `uv run pytest -q`
- 린트: `uv run ruff check . && uv run ruff format --check .`
- 실제 실행: `./run.sh table --force` (네트워크·실계정 사용)

## 규칙

- 런타임은 표준 라이브러리만. 의존성은 dev 그룹(pytest, ruff)만.
- 토큰 값은 출력·로그·캐시·테스트 픽스처에 넣지 않는다. 테스트는 가짜 값만.
- 토큰 갱신·자격 파일 쓰기 금지. 사용자 설정 파일(`~/.claude/settings.json`, herdr `config.toml`) 자동 수정 금지.
- 사용량 창은 슬롯(primary/secondary)이 아니라 길이(7일)로 고른다.
- 작업판(engram)은 오케스트레이터가 맡는다.
