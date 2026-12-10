# herdr-usage

A [herdr](https://github.com/ogulcancelik/herdr) plugin that shows how much of its usage limit each
agent CLI logged in on your machine has used (% used, time until reset). It covers all 24 of herdr's
default agents.

```
Claude ~1% · Codex 15% · Cursor 56% · Antigravity 4% · Grok 55%
```

- **All 24 herdr agents.** Every agent kind herdr knows is detected. Where an agent has a limit we
  can read, you get the numbers; otherwise its row says *No limit info*, *Not logged in* or why.
- **One small Rust binary, no runtime.** Starts instantly; nothing to install besides the plugin.
- **Claude without statusLine setup.** Claude Code usage is read with no change to your
  `~/.claude/settings.json`.

## Install

```sh
herdr plugin install ryunae/herdr-usage
```

The install step builds the binary with `cargo` when Rust is installed. Without Rust it downloads the
prebuilt binary of the pinned release and checks its SHA-256 before using it (macOS and Linux,
arm64 and x86_64).

Requirements: herdr 0.9.0+, macOS or Linux, `sh` and `curl` (preinstalled on both), and `shasum` or `sha256sum`.
Rust is optional. Windows is not supported yet.

Open it with the `ryunae.herdr-usage.show` action, or bind a key in herdr's `config.toml`:

```toml
[[keys.command]]
key = "prefix+u"
type = "plugin_action"
command = "ryunae.herdr-usage.show"
description = "Agent usage"
```

One line in the tab bar (optional; `[ui]` section of `config.toml`). Install links the binary at a
fixed path that stays the same across plugin updates (under `$XDG_STATE_HOME` instead of
`~/.local/state` if you set it):

```toml
tab_bar_right = [
  { type = "command", command = "~/.local/state/herdr/plugins/ryunae.herdr-usage/bin/herdr-usage line", interval_seconds = 60, timeout_seconds = 60 },
]
```

`~` before a number means it came from a local record or is stale, not from a fresh API call. If it was recorded an hour or more ago its age follows, e.g. `Claude ~9% (19h)`.

## In the sidebar

Each agent row in herdr's sidebar can show that pane's model, effort and usage:

```
● Engram · Note
  claude · opus-5.5 · max · 54%
```

The plugin sends the values when herdr starts, when an agent's status changes and when you move
to another pane. herdr decides where they show, so add the rows to `config.toml` yourself
(`herdr-usage sidebar --print-config` prints them), then run `herdr server reload-config`:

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

| Token | Example | Meaning |
|---|---|---|
| `$usage` | `54%` | The agent's main window (weekly when there is one). `~` marks cached numbers |
| `$usage_low` `$usage_mid` `$usage_high` | `54%` | The same number under one name by level (below 50, 50 to 80, 80 and up), so each level can have a colour |
| `$model` | `opus-5.5` | The model that pane's session last used (Claude Code, Codex, Grok Build). Antigravity: its model setting, the same for all its panes |
| `$effort` | `max` | That session's effort, for the same agents |

Without colours, use `$usage` alone. Values disappear 10 minutes after the last update, so the
sidebar never shows numbers from a plugin that stopped running. The rows apply to the expanded
sidebar only.

## The view

One row per agent: a bar for the main window (weekly when there is one), % used and time until reset.
Keys: `↑`/`↓` (or `k`/`j`) move, `Enter` details, `Esc` back, `r` refresh, `q` quit.
It works in narrow windows (columns drop out), with `NO_COLOR`, and in terminals without UTF-8.
`herdr-usage table`, `line` and `json` print the same data as text.

## Supported agents

"Verified" means checked on a real machine with a logged-in account. The rest follow each tool's
docs and source code and may need fixes; reports are welcome.

| Agent | What is shown | Where it comes from | Verified |
|---|---|---|---|
| Claude Code | 5h, weekly (+ per-model weekly) | OAuth usage API → `~/.claude.json` cache → `claude -p /usage` | yes |
| Codex | 5h, weekly | `chatgpt.com` usage API → latest session log | yes |
| Grok | weekly / monthly credits | Grok billing API → Grok's own log | yes |
| Cursor | monthly plan usage | Cursor dashboard API | yes |
| Antigravity (`agy`) | 5h, weekly per model group | `agy usage --json` | yes |
| Hermes Agent | login + which provider it uses | `~/.hermes/auth.json` | yes |
| Gemini CLI | daily per model | Code Assist quota API (while the CLI's token is fresh) | no |
| Devin | daily, weekly | Devin/Windsurf user status API | no |
| Cline | 5h, weekly, monthly | Cline usage-limits API | no |
| oh-my-pi (`omp`) | its cached limits | `~/.omp/agent/agent.db` (read-only) | no |
| OpenCode | 5h, weekly, monthly (OpenCode Go only) | OpenCode Go usage API | no |
| GitHub Copilot | monthly premium requests | `copilot_internal/user` with `GH_TOKEN` | no |
| Kimi Code | 5h, weekly | Kimi usages API (while the CLI's token is fresh) | no |
| Kiro | monthly credits | CodeWhisperer usage limits | no |
| Factory Droid | 5h, weekly, monthly | Factory limits API with `FACTORY_API_KEY` | no |
| Amp | daily free tier, free credits | `amp usage` | no |
| Kilo Code | monthly Kilo Pass | Kilo API | no |
| Muse Code | 5h, weekly | Muse key API (token in file only) | no |
| Pi, Mastra Code, Qoder CLI, Qwen Code, Letta Code, maki | login only, *No limit info* | these have no readable limit | no |

Agents that are not installed are not shown.

## Privacy

- Login tokens are **read only**: used in the request header to the agent's own service, and never
  stored, logged, printed or sent anywhere else.
- Tokens are never refreshed and credential files are never written (refreshing could log the real
  CLI out). Keychain items that would trigger a macOS permission prompt are not read.
- Results are cached for 5 minutes in herdr's plugin state directory: numbers, times and account
  names only.
- No config file of yours is changed.

## Compared with senna-lang/herdr-agent-usage

[herdr-agent-usage](https://github.com/senna-lang/herdr-agent-usage) is an excellent plugin with a
different focus. Pick the one that fits.

| | herdr-usage | herdr-agent-usage |
|---|---|---|
| Agents | all 24 herdr agents (17 with limits) | Claude, Codex, OpenCode Go, Grok |
| Claude | no setup | needs a statusLine hook |
| Per-pane context meter | – | yes |
| Toasts, burn rate / run-out prediction | – | yes |
| API-key spend | – | yes |
| herdr desktop app layout | – | yes |
| Maturity | new | more mature and tested |
| Runtime | single Rust binary | single Go binary |

## Credits

Ways to read some limits were learned from these MIT-licensed projects (no code copied):
[senna-lang/herdr-agent-usage](https://github.com/senna-lang/herdr-agent-usage) (omp usage table),
[levi-qiao/herdr-agent-usage](https://github.com/levi-qiao/herdr-agent-usage) (Cursor, Devin,
OpenCode Go, Kilo, Muse) and [steipete/CodexBar](https://github.com/steipete/CodexBar) (Gemini,
Antigravity, Cline, Copilot, Kimi, Kiro, Factory, Amp). Each provider file names its source.

## Development

```sh
cargo test
cargo clippy -- -D warnings
cargo fmt --check
cargo build --release && herdr plugin link .   # `plugin link` does not run the build step
sh scripts/install.sh                           # also links the tab bar path to this checkout
./run.sh table --force                          # real accounts, network
```

Design notes: `docs/plans/2026-12-08-all-agents-rust.md`.

## License

MIT
