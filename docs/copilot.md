# GitHub Copilot project hooks

On Ubuntu or macOS, run
`npx --offline --no-install duxit init --agent copilot` with a local npm
installation or `duxit init --agent copilot` with a standalone binary on PATH.
Run setup yourself at the repository root. Inspect `.github/hooks/duxit.json`
before trusting the workspace. Start a new session.

Setup keeps unrelated entries and sibling files. Repeat setup to switch
between `duxit hook copilot` and `npx --offline --no-install duxit hook copilot`
when adding or removing a local or hoisted binary. Remove those entries
to uninstall. No global, trust or MCP settings are required.

## Client support

Use clients supporting the PascalCase events in the
[GitHub hooks reference](https://docs.github.com/en/copilot/reference/hooks-reference)
and [VS Code hooks reference](https://code.visualstudio.com/docs/agents/reference/hooks-reference).
The generated file selects the VS Code-compatible input format. The adapter
returns both top-level fields for Copilot and nested fields for VS Code Local.

| Client | PreToolUse | PostToolUse | Stop |
| --- | --- | --- | --- |
| Copilot CLI and VS Code with Copilot runtime | Deny | Advise | Block once |
| VS Code Local with hooks enabled | Deny | Advise | Block once |
| GitHub cloud agent | Deny | Advise | Block once within the job timeout |

For cloud jobs, commit the reviewed hook file and provide Duxit in the
Linux job environment before the agent starts. The npm command runs offline.
Local installations do not carry over. Check organization policies and
hook logs if commands do not run.

In a test branch, ask Copilot to add `<input style="font-size:14px">` to an
HTML file. With standard rules enabled the agent should receive a focus
zoom warning. Try a change to `duxit.json` to verify protection.

Recognized edits, replacements and patches get file advice. Policy files
are protected in both modes. In strict mode, recognized shell pushes with
new errors in outgoing commits are denied. A stop with blocking Git changes
requests one retry. Earlier work may be included. Shell matching is
heuristic. Other tools and disabled hooks can bypass these checks.
Keep [CI enforcement](phase-4.md) enabled. Copilot CLI
1.0.129 ran a live session. VS Code and the cloud agent were tested with
synthetic events ([evidence](clients.md)).
