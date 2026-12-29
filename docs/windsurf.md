# Windsurf Cascade workspace hooks

On Ubuntu and macOS, run setup yourself from the workspace root.

- For a local npm install, run `npx --offline --no-install duxit init --agent windsurf`.
- For a standalone binary on PATH, run `duxit init --agent windsurf`.

Before trusting the workspace, open **the file reported by `duxit init`**
and review all three Duxit commands. Setup uses `.windsurf/hooks.json`
by default. If `.devin/hooks.json` already exists, setup uses that file
instead. If both files exist, choose one before setup to avoid duplicates.

Make sure the editor can find `npx` or `duxit` on PATH. In the Command
Palette, run **Developer: Reload Window**.

Devin CLI uses a different hook format and is outside this integration.

Setup preserves unrelated hooks. Repeat it after changing installation
methods. Local or hoisted npm binaries use
`npx --offline --no-install duxit hook windsurf`. Otherwise the command is
`duxit hook windsurf`. Remove the three generated entries to uninstall.
Global settings and trust records stay unchanged.

## Check the integration

In a disposable workspace, ask Cascade to edit `duxit.json`. Check that
Cascade denies the write with an explanation and leaves the file unchanged.
This verifies that the editor is running the protection hook.

With the standard rules enabled, ask Cascade to save
`<input style="font-size:14px">` in `test.html` at the workspace root.
Some editors hide external command output even with `show_output` enabled.
If you cannot see the findings, replay the post-write hook in a terminal
from the workspace root. Use the command from the reviewed hook file.

```sh
# Local npm installation
echo '{"agent_action_name":"post_write_code","tool_info":{"file_path":"test.html"}}' |
  npx --offline --no-install duxit hook windsurf
```

```sh
# Standalone binary on PATH
echo '{"agent_action_name":"post_write_code","tool_info":{"file_path":"test.html"}}' |
  duxit hook windsurf
```

Look for `duxit/min-input-font-size` and the iPhone focus zoom warning.
Change the size to `1rem`, save and rerun the same command. The warning
should clear. Replay checks the current file and cannot confirm whether
Cascade ran the original post-write hook.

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

The tests replay events. See [client evidence](clients.md) for what is still
to be checked in a live session.
