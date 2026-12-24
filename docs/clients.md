# Client evidence

This page records which agent clients ran Duxit's hooks, and how.

- **Live** means the real client ran a whole session, loaded the hooks from
  `duxit init --agent <name>` and called its own tools. A
  [scripted local model](../scripts/live/mock-model.mjs) replaced the hosted
  one, so a run needs no account and gives the same result each time. It
  shows what the client does with Duxit. It does not show how a hosted model
  reacts to the advice.
- **Replayed** means a test sent the documented event JSON to `duxit hook`.
  The client itself did not run.

## Live sessions

Recorded on 2026-12-24, Linux x64, with the 0.6.0 source.
The [Live clients workflow](../.github/workflows/live-clients.yml) repeats
them on Ubuntu and macOS.

| Check | Claude Code 2.1.357 | Codex 0.180.0 | Gemini CLI 0.74.1 | Copilot CLI 1.0.129 | OpenCode 1.19.6 | Cline CLI 3.0.77 |
| --- | --- | --- | --- | --- | --- | --- |
| Setup twice, beside Cursor's hooks, changes nothing | Yes | Yes | Yes | Yes | Yes | Yes |
| A team hook that was there first still runs | Yes | Yes | Yes | Yes | Not tested | Not supported |
| A clean edit gives no advice | Yes | Yes | Yes | Yes | Yes | Yes |
| The model reads the advice for a bad edit | Yes | Yes | Yes | Yes | Yes | Yes |
| A write to `.duxit/rules/` is denied | Yes | Yes, for the whole patch | Yes | Yes | Yes | Yes, run ends |
| A shell write to `duxit.json` is denied | Yes | Yes | Yes | Yes | Yes | Yes, run ends |
| `duxit propose` leaves the active rules alone, and the agent cannot accept | Yes | Yes | Yes | Yes | Yes | Yes, run ends |
| A strict push with an error is denied | Yes | Yes | Yes | Yes | Yes | Yes, run ends |
| A stop with an error is held once, then allowed | Yes | Yes | Yes | Yes | No retry. TUI warning | Completion tool cancelled |

Codex's protected write is one patch that adds an ordinary file and a rule
file. Neither is written. In the OpenCode TUI, the session shows the idle
warning, and a child session causes no scan of its own.

### What the live runs showed

- **Gemini CLI:** `--skip-trust` did not load the project hooks. They ran
  after the folder was trusted (`~/.gemini/trustedFolders.json`).
- **Copilot CLI:** `copilot -p` skips `.github/hooks` in a folder that is not
  trusted, and prints a warning.
- **Cline CLI:** a cancelled tool ends the run with `aborted`. With `--json`
  the output does not contain Duxit's reason.

## Replayed only

These clients need an account or a desktop editor. The tests in
[`agent.rs`](../crates/duxit-cli/tests/agent.rs) replay their events.

| Client | Tests | Still to check in a live session |
| --- | --- | --- |
| [Cursor](cursor.md) editor and background agent | `cursor_*` | The follow-up limit, in each of the two. |
| [Copilot](copilot.md) in VS Code and the cloud agent | `copilot_cli_cloud_and_vscode_share_policy` | Cancellation and feedback. |
| [Antigravity CLI](antigravity.md) | `antigravity_*` | Advice at the next invocation, and continuation. The hooks stay experimental until then. |
| [Windsurf Cascade](windsurf.md) | `windsurf_*` | Whether the editor shows the reports. |
| [Cline](cline.md) in VS Code | `cline_*` | More than one workspace root. |

To record one, follow the "try it" steps in the client's guide and add a
row with the client version, OS, steps and result.

## Repeat the live sessions

On Ubuntu and macOS, from this repository:

```sh
cargo build --release -p duxit-cli
npm install --prefix /tmp/duxit-clients @openai/codex@0.180.0
node scripts/live/clients.mjs target/release/duxit \
  codex=/tmp/duxit-clients/node_modules/.bin/codex
```

Client names are `claude`, `codex`, `gemini`, `copilot`, `opencode`,
`opencode-tui` and `cline`. npm makes no `.bin/cline`: use
`node_modules/cline/bin/cline`. Each session uses a temporary home folder, so
it does not read your settings. A closed proxy and `DO_NOT_TRACK=1` keep the
clients off the network. A client that ignores both can still reach it. Add
`--keep` to keep the workspace, the model requests and the output. The exit
code is 1 when a check fails.
