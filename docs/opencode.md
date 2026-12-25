# OpenCode project plugin

Duxit can check an OpenCode tool call before a write or push and append
findings to the agent's edit result. The plugin also requests a terminal
notification when a session goes idle with blocking errors.

## Setup on Ubuntu and macOS

Run setup yourself from the workspace root.

- For a local npm installation, run `npx --offline --no-install duxit init --agent opencode`.
- For a standalone binary on PATH, run `duxit init --agent opencode`.

Review `.opencode/plugins/duxit.js` before restarting OpenCode in the
workspace. OpenCode loads [local plugins](https://opencode.ai/docs/plugins/)
automatically. Only open workspaces whose plugins you trust.

The plugin runs `duxit hook opencode` on PATH or
`npx --offline --no-install duxit hook opencode` for local or hoisted npm
installs. Make sure the relevant command is available to OpenCode. Repeat
setup after switching installation methods. Setup leaves other plugins,
`opencode.json` and global settings alone. It refuses to overwrite a
customized `duxit.js`. Remove the generated file and restart to uninstall.

## Try it in a test branch

1. Ask OpenCode to write `<input style="font-size:14px">` to an HTML file.
   With standard rules enabled, the tool result should include the iPhone
   focus zoom warning. Change the size to `1rem` to clear it.
2. Ask OpenCode to edit `duxit.json`. The plugin should reject the tool
   call with an explanation and leave the file unchanged.

Both cases, and the idle warning in the TUI, were checked with OpenCode 1.19.6
using a local mock model ([evidence](clients.md)).

## Coverage

| Event | Behavior |
| --- | --- |
| `tool.execute.before` | Protects policy and plugin files on recognized writes and patches. Checks Bash commands for policy writes, human-only operations and pushes. Strict mode blocks recognized pushes with new errors in outgoing commits. |
| `tool.execute.after` | Appends edit advice and applicable Unslop questions to the existing tool result. |
| `session.idle` | Checks Git changes only when a top-level session goes idle. Child sessions and failed session lookups skip the scan. Requests a warning in the TUI for blocking errors. No automatic retry. |

The plugin recognizes `write`, `edit`, `multiedit`, `apply_patch` and
`bash`. Shell matching is heuristic. Shell writes and third-party tools
can miss edit feedback. Idle checks may include earlier changes.
Headless sessions can miss notifications. If the check process fails or
times out, the plugin requests a warning and lets the tool proceed.
Keep a required `duxit check` in CI. See [shared agent policy](phase-4.md).
