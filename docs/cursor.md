# Cursor project hooks

Duxit uses Cursor’s
[project hooks](https://cursor.com/docs/agent/hooks) including `preToolUse`
and `postToolUse`. These instructions cover Ubuntu and macOS.

## Set up the workspace

From the repository root, run `npx --offline --no-install duxit init --agent cursor`
with a local npm installation, or `duxit init --agent cursor` with a standalone
binary on PATH. Run setup yourself.

Duxit finds the nearest Duxit project or creates one. It adds four commands
to `.cursor/hooks.json` there. Open that folder as a trusted workspace only
after reviewing the commands. Check Cursor Settings → Hooks and restart
the session if needed. No global settings or trust records change.

With a local or hoisted npm binary, Cursor runs
`npx --offline --no-install duxit hook cursor`. Otherwise it runs
`duxit hook cursor`. Ensure Cursor can find the executable on PATH.
Repeat setup to switch between these commands. Setup preserves unrelated
hooks. To uninstall, remove the four Duxit entries.

## What to expect

| Event | Behavior |
| --- | --- |
| `preToolUse` | Denies recognized writes and deletes targeting protected files, including Duxit rules and agent settings. |
| `postToolUse` | Returns findings and applicable Unslop review questions to the agent in `additional_context`. |
| `beforeShellExecution` | Denies recognized policy writes and human-only commands. In strict mode, blocks a recognized push with new errors in outgoing commits. |
| `stop` | After successful completion, strict mode requests one follow-up for blocking Git changes. An aborted, failed or repeated stop gets no follow-up. |

Try asking Cursor Agent to write `<input style="font-size:14px">` in an
HTML file on a test branch. With the standard rules enabled, the agent
should receive an iPhone focus zoom warning. Changing it to `1rem` clears
the warning. Advisory mode still protects policy files.

The adapter recognizes Write, Edit, StrReplace and Delete tool events with
`path`, `file_path`, `target_file` or `filePath`. Delete gets only the
pre-check. Other payloads, Tab completions, manual edits and shell writes
can miss immediate feedback. Shell matching is heuristic. The stop check
can include pre-existing changes and cannot force a fix. Keep a required
`duxit check` in CI. See [shared agent policy](phase-4.md).

## Background agents

Local setup does not install Duxit in a remote machine. To test a background
agent separately, include the reviewed project hooks in its checkout,
install the CLI in that environment, and repeat the HTML test. Check the
hook logs for the edit response and try a protected write in a disposable
branch. Background execution has not been verified with a live Cursor agent.

Hooks work without MCP. Cursor reads `.cursor/mcp.json` separately.
The optional [MCP setup](mcp.md) writes `.mcp.json` for compatible clients.

The tests replay events. See [client evidence](clients.md) for what is still
to be checked in a live session.
