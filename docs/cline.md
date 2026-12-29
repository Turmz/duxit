# Cline workspace hooks

On Ubuntu and macOS, run setup yourself at the root of the workspace you open in Cline.

- With a local npm installation, run `npx --offline --no-install duxit init --agent cline`.
- With the standalone binary on PATH, run `duxit init --agent cline`.

Review `.clinerules/hooks/PreToolUse` and `.clinerules/hooks/PostToolUse`
before enabling **Hooks** in Cline's settings. Start a new task. On Windows,
setup writes the corresponding PowerShell scripts with a `.ps1` extension.
Make sure Cline can find the executable on PATH. No global setting changes.

Setup checks both paths before creating a project. It refuses to overwrite a
custom script. If you already manage these hooks, integrate `duxit hook cline`
into your own scripts. Forward the same event JSON over stdin and preserve
cancellations from either check in the single JSON response. A local or hoisted
npm install uses `npx --offline --no-install duxit hook cline`. Repeat setup
after switching installation methods. Remove only the two Duxit scripts
to uninstall.

## Verify the integration

In a disposable workspace with standard rules enabled, ask Cline to save
`<input style="font-size:14px">` in an HTML file. The next model call should
receive a warning about zoom on iPhone Safari. Change the size to `1rem`
to clear it. Try editing `duxit.json` in a separate task to verify that
the pre-tool hook cancels the write.

## What Cline can enforce

| Event | Duxit behavior |
| --- | --- |
| PreToolUse | Protects policy and hook files on editor writes and patches. Checks shell commands in a batch individually. Strict mode blocks recognized pushes with new errors in outgoing commits. |
| PostToolUse | Returns advice for successful file edits in `contextModification`, including applicable Unslop questions. |
| Completion tool | In a Git worktree, strict mode checks changes before `submit_and_exit` or `attempt_completion` when Cline emits a pre-tool event. |

A cancellation can end the run. Review the reason, fix the errors and
resume the task. Cline has no automatic stop retry. A final message without
a completion tool can skip the check. Shell matching is heuristic. Keep
`duxit check` in CI.

The adapter targets [Cline workspace hooks](https://github.com/cline/cline/blob/main/.clinerules/hooks/README.md)
and supports `editor`, `apply_patch`, `run_commands`, `write_to_file`,
`replace_in_file` and `execute_command`. Clients must pass the file path,
patch or command parameters to the hook. Check that your client enables
file hooks and honors cancellation before relying on them.

Cline CLI 3.0.77 ran a live session ([evidence](clients.md)). There, a
cancelled tool ended the run.

## Multi-root workspaces

VS Code runs each workspace hook in its own folder. Cline lists all open
roots without identifying which one owns the command or task. When multiple
roots are listed, Duxit skips Git-based push and completion checks to avoid
cancelling work because of changes in another repository. Protected writes
and human-only commands are still checked. Open one repository per window
for strict Git checks, or run `duxit check --changed` from the target project.

On Unix, rerun setup if a checkout or copy removed the executable bit from
either generated script. Setup restores it for matching Duxit scripts.
