# Antigravity CLI project hooks

Google’s `agy` CLI reads project hooks from `.agents/hooks.json`. This adapter
is experimental. It has been tested with synthetic events. Verify it in
a disposable workspace before relying on your client version.

## Ubuntu and macOS

Run `npx --offline --no-install duxit init --agent antigravity` from the
repository root with a local npm installation. For a standalone binary
on PATH run `duxit init --agent antigravity`. Run setup yourself.

Inspect the `duxit` entry in `.agents/hooks.json` before trusting the
workspace. Start a new `agy` session. Hooks may run from `.agents`.
Make sure the CLI can find `npx` or `duxit` on PATH. The generated command
uses `npx --offline --no-install duxit hook antigravity` for local or
hoisted installs and `duxit hook antigravity` otherwise.

Repeat setup to switch installation methods. Setup preserves other named
hooks and refuses to replace a customized `duxit` entry. Remove that entry
to uninstall. Gemini CLI, MCP, trust and user settings are independent.

## Verify the hooks

1. Ask the agent to add `<input style="font-size:14px">` to a tracked
   HTML file. With standard rules enabled, check for the iPhone focus
   zoom warning before the next model call. Change the size to `1rem`.
2. Ask it to write to `duxit.json`. The pre-tool hook should deny the
   change. Check that normal reads still work.
3. In a strict test project, introduce a blocking error and let the agent
   finish. Expect at most one continuation request.

## Limits

- `PreToolUse` checks `write_to_file`, `replace_file_content`,
  `multi_replace_file_content` and `run_command`. Shell detection is
  heuristic. Strict mode checks outgoing commits on recognized pushes.
- `PostToolUse` provides no feedback channel. On each `PreInvocation`
  after the first, Duxit checks Git changes and injects temporary advice
  through `injectSteps`. Reports can repeat or include earlier work.
  Without another invocation the agent may miss advisory feedback.
- `Stop` can request a continuation on a normal `NO_TOOL_CALL` finish
  with execution number zero and new strict errors. Duxit skips errors
  and active continuations. Other client payloads may skip the check.
- Use one project per workspace and keep a required `duxit check` in CI.
  See [shared agent policy](phase-4.md).

The tests replay events. See [client evidence](clients.md) for what is still
to be checked in a live session.
