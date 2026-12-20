# Windsurf Cascade workspace hooks

On Ubuntu and macOS, use a Duxit build with Windsurf support. From the
workspace root, run setup yourself.

- For a local npm install, run `npx --offline --no-install duxit init --agent windsurf`.
- For a standalone binary on PATH, run `duxit init --agent windsurf`.

Review the commands in `.windsurf/hooks.json` before trusting the workspace.
In the Command Palette, run **Developer: Reload Window**. Make sure the
editor can find `npx` or `duxit` on PATH.

Setup uses an existing `.devin/hooks.json` for Devin Desktop's Cascade
hooks. If both files exist, choose one before setup to avoid duplicates.
Devin CLI uses a different hook format and is outside this integration.

Setup preserves unrelated hooks. Repeat it after changing installation
methods. Local or hoisted npm binaries use
`npx --offline --no-install duxit hook windsurf`. Otherwise the command is
`duxit hook windsurf`. Remove the three generated entries to uninstall.
Global settings and trust records stay unchanged.

## Check the integration

In a disposable workspace, ask Cascade to add
`<input style="font-size:14px">` to an HTML file. With standard rules enabled,
look for an iPhone focus zoom warning in the hook output. Change the size
to `1rem` and check that the warning clears. Ask Cascade to edit `duxit.json`
and check that the edit is denied with an explanation.

| Event | Behavior |
| --- | --- |
| `pre_write_code` | Protects Duxit policy and hook files in both modes. |
| `pre_run_command` | Denies recognized policy writes and human-only commands. In strict mode, checks outgoing commits on recognized pushes. |
| `post_write_code` | Checks the saved file and prints advice, including applicable Unslop questions. |

A denied action exits with code 2 and sends the reason to Cascade on stderr.
Post-edit advice is for the user. Visibility depends on the editor's
`show_output` support. Cascade does not inject that output into the model
or support a blocking stop retry. For agent feedback, add this instruction
to your workspace rules.

> After editing, run `duxit check --changed` in the Git workspace and address
> the findings before finishing.

Use the local npm prefix if needed. Shell matching is heuristic. Keep a
required `duxit check` in CI. See [shared agent policy](phase-4.md) and
[Cascade hooks](https://docs.devin.ai/desktop/cascade/hooks).
