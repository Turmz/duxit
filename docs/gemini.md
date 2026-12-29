# Gemini CLI project hooks

Duxit can check Gemini CLI file edits and give feedback before the agent finishes.
Use a Gemini CLI version that supports project hooks in `.gemini/settings.json`
(`BeforeTool`, `AfterTool` and `AfterAgent`). Tested with Gemini CLI 0.74.1
on Linux ([evidence](clients.md)). `--skip-trust` alone did not load the hooks:
trust the folder.

## Setup on Ubuntu and macOS

Run these commands from the repository root.

```sh
npm install -D @duxit/cli
npx duxit init --agent gemini
```

With a standalone binary on PATH, run `duxit init --agent gemini` instead.
Run setup yourself. Duxit creates a project if needed or uses the nearest
existing Duxit root. It merges three hooks into `.gemini/settings.json`.
Review this file before sharing it with your team.

1. Open Gemini CLI in the project. Trust the project only if you know its contents.
2. Open `/hooks`, inspect the three Duxit commands (`duxit-before-tool`,
   `duxit-after-tool` and `duxit-after-agent`) and enable them if you trust them.
   Reload or start a new session if necessary.
3. In a test branch, ask Gemini CLI to add an input with `style="font-size:14px"`
   to an HTML file. With `@duxit/standard-rules` enabled, look for a warning
   about iPhone Safari focus zoom. Changing the size to `1rem` clears it.

With a local or hoisted npm binary the command is
`npx --offline --no-install duxit hook gemini`. Otherwise it is
`duxit hook gemini`. Ensure the relevant executable is available to Gemini CLI.
Run setup again after changing installation methods. Repeating setup keeps
other settings and hooks and does not duplicate the generated entries. To
uninstall, remove only those entries from `.gemini/settings.json`.

## Behavior

| Event | Duxit behavior |
| --- | --- |
| BeforeTool | Inspect `write_file` and `replace` paths. Deny direct edits to Duxit policy, proposals, baseline and hook settings. Check recognized `run_shell_command` calls for policy writes, human-only commands and `git push`. |
| AfterTool | Check the edited file after `write_file` or `replace`, respecting ignores, baselines and report caps. Return advice in `hookSpecificOutput.additionalContext`, including the Unslop checklist when applicable. |
| AfterAgent | Check Git changes. In strict mode, a new error returns `decision: "deny"` once so Gemini CLI retries. On a repeated stop, report remaining problems to the user. |

Advisory mode is the default. Strict mode also blocks a recognized push
with new errors in outgoing commits. Policy files stay protected in both
modes. Use `duxit propose` for rule changes. See [agent policy](phase-4.md)
for the shared Git and baseline behavior.

Only `write_file` and `replace` get immediate file feedback. Shell writes and
other tools can miss that step. Shell command matching is heuristic.
`AfterAgent` uses Git changes in the project around the hook working directory
and can include pre-existing work. Hook failures do not enforce policy. Keep a
required `duxit check` in CI.

## MCP is optional

Hooks work without MCP. The separate `--mcp` flag writes `.mcp.json` for
clients that read it. For Gemini CLI, add the following to `.gemini/settings.json`
if you want [read-only MCP tools](mcp.md) with npm.

```json
{
  "mcpServers": {
    "duxit": {
      "command": "npx",
      "args": ["--offline", "--no-install", "duxit", "mcp"]
    }
  }
}
```

Duxit does not edit Gemini CLI `mcpServers`, trust records or global settings.
