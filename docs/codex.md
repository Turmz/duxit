# Codex project hooks

Duxit can check Codex patches and give feedback before the agent finishes.
Use a Codex client with project hooks, including `apply_patch` events.
Tested with Codex CLI 0.172.0-alpha.2 on Linux. Other clients and older
versions may expose different events.

## Setup on Ubuntu and macOS

From the repository root, with a Duxit build that includes Codex support, run

```sh
npm install -D @duxit/cli
npx duxit init --agent codex
```

With a standalone binary on PATH, run `duxit init --agent codex` instead.
Run setup yourself. Duxit creates a project if needed or uses the nearest
existing Duxit root. It merges three hooks into `.codex/hooks.json`.
Review this file before sharing it with your team.

1. Open Codex in the project. Trust the project only if you know its contents.
2. Open `/hooks`, inspect the three Duxit commands and approve them if you
   trust them. Reload or start a new session if necessary. Trust is local
   to each user and may need renewal after a command changes.
3. In a test branch, ask Codex to add an input with `style="font-size:14px"`
   to an HTML file. With `@duxit/standard-rules` enabled, look for a warning
   about iPhone Safari focus zoom. Changing the size to `1rem` clears it.

With a local or hoisted npm binary the command is
`npx --offline --no-install duxit hook codex`. Otherwise it is
`duxit hook codex`. Ensure the relevant executable is available to Codex.
Run setup again after changing installation methods. Repeating setup keeps
other hooks and does not duplicate the generated entries. To uninstall, remove
only those entries from `.codex/hooks.json`.

## Behavior

| Event | Duxit behavior |
| --- | --- |
| PreToolUse | Inspect `apply_patch` paths, including both ends of a move. Deny direct edits to Duxit policy, proposals, baseline and hook settings. Check recognized Bash commands for policy writes, human-only commands and `git push`. |
| PostToolUse | Check the surviving files in the patch, respecting ignores, baselines and report caps. Return advice to Codex, including the Unslop checklist when applicable. |
| Stop | Check Git changes. In strict mode, a new error asks Codex to continue once. On a repeated stop, report remaining problems to the user. |

Advisory mode is the default. Strict mode also blocks a recognized push
with new errors in outgoing commits. Policy files stay protected in both
modes. Use `duxit propose` for rule changes. See [agent policy](phase-4.md)
for the shared Git and baseline behavior.

Only native patches get immediate file feedback. Shell writes and other
tools can miss that step. Shell command matching is heuristic. Stop uses
Git changes in the project around the hook working directory and can include
pre-existing work. Hook failures do not enforce policy. Keep a required
`duxit check` in CI.

## MCP is optional

Hooks work without MCP. The separate `--mcp` flag writes `.mcp.json` for
clients that read it. For Codex, add the following to the trusted project's
`.codex/config.toml` if you want [read-only MCP tools](mcp.md) with npm.

```toml
[mcp_servers.duxit]
command = "npx"
args = ["--offline", "--no-install", "duxit", "mcp"]
```

Duxit does not edit Codex TOML files, trust records or global settings.
