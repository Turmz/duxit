# Phase 4: agent integration

Status: **built, waiting for review.** Branch `phase-4/agent-integration`. PLAN.md §6, Phase 4.

## What is built

| Command | What it does |
|---|---|
| `duxit init --agent claude` | Adds duxit's hooks to `.claude/settings.json` at the project root (also when run in a subfolder) and keeps the settings that are there. Creates `duxit.json` only when there is no project yet. Running it again changes nothing. |
| `duxit hook claude` | The one command every hook runs. It reads Claude Code's hook JSON on stdin and answers on stdout. |
| `duxit check --changed` | Checks the files changed in git: commits not pushed yet, staged and unstaged changes, and untracked files. |
| `duxit propose <file>` | Runs the fixtures of a rule file. Only if they pass, saves it as `.duxit/proposals/<id>.md`. |
| `duxit accept [<id>]` | Shows the proposal and asks "Accept? [y/N]". Then moves it into `.duxit/rules/`, over the rule with the same id. It refuses a proposal that changed while you read it, whose rule id no longer matches its name, or that names a built-in rule. With no id, it lists the proposals. Only works at a terminal. |
| `duxit explain <rule>` | Prints a rule's severity, text, options and source file. |

### What the hooks do

| Claude Code event | duxit does |
|---|---|
| After `Edit`, `Write`, `MultiEdit`, `NotebookEdit` (PostToolUse) | Checks the edited file in phase `edit`. Problems go to the agent as advice. Nothing blocks. |
| `Stop` (the agent wants to finish) | `check --changed` in phase `done`. In strict mode, a new error sends the agent back once, with the report. If it stops again with problems left, it may stop, and you see the report. Nothing changed: nothing is checked. |
| `Bash` with `git push` (PreToolUse) | Checks the committed version of each file the push sends (phase `push`), whatever the working copy holds. A blocking problem refuses the push. |
| File edits to `duxit.json`, `.duxit/rules/**`, `.duxit/proposals/**`, `.duxit/baseline.json` at any depth, and to `.claude/settings.json` / `.claude/settings.local.json` (PreToolUse) | Refused, also through `..` in the path, through a symlinked folder, and outside a project (`~/.claude/settings.json`). The reason tells the agent to use `duxit propose`. |
| `Bash` that runs `duxit accept`, `duxit baseline` or `duxit init`, or that writes those files (PreToolUse) | Refused. |

If duxit itself fails in a hook (bad input, bad `duxit.json`), it exits 1. Claude Code
shows "hook failed" and does not block the agent.

### Cross-file checks on push

The agent hook resolves `HEAD` once. It checks outgoing files against tracked
regular files at that revision. Imports can reach sibling packages in the same
repository. Outgoing files and glob searches stay scoped to the project.
The snapshot covers translation
catalogs, SCSS imports, TypeScript path aliases and components in the template folder or its ancestors. It
reads Git blobs on demand and keeps facts in memory. It never checks out
files or updates the working-tree index cache.

A local fix to a missing translation still needs to be committed. A staged
change to a token file cannot break a clean commit. For each input glob in
[`requires`](rules.md#generated-inputs), `options.sources` or `options.files`,
the hook uses committed matches first. Only if there are none can it read
ignored regular files on disk. Ordinary untracked files, symlinks and
submodules remain absent. This hook checks the current
branch and does not parse arbitrary push refspecs.

Starting at the command’s working directory, the hook uses the nearest
`duxit.json` in the commit. That file supplies the mode, global and per-rule
ignores, plugin list and options. The hook reads `.duxit/rules/*.md` and
`.duxit/baseline.json` from the same commit. A local switch to advisory mode
affects editing and completion immediately. It affects pushes once committed.

Built-in plugins come from the running binary. For an external plugin,
Duxit looks for `node_modules/<name>/package.json` in the project directory
and then its parents, using the first installation it finds. It loads the
package’s `duxit.rules` folder (default `rules`). Install dependencies from
the matching lockfile. The hook does not verify installed versions or
download missing packages. Missing plugins, unreadable policy files and
linked policy paths produce hook errors. Clients may allow a push after
a hook error, so keep CI enabled.

## What the hooks cannot stop, and what does

The agent runs as your user, so it can change any file you can, the hooks included (for
example in a script the shell check does not see). The hooks stop mistakes. The guarantee
is on GitHub, where the agent cannot reach:

- `duxit check` (phase `ci`, the default) lists every change this branch makes to
  `duxit.json`, `.duxit/rules/`, the baseline and `.claude/settings*.json`:
  "Changed in this branch, for a person to review: ...". In JSON it is `protectedChanges`.
  In GitHub Actions it is also a warning on the run, so it is not lost in a long log.
- CI must fetch the default branch for the compare. Example step:
  ```yaml
  - uses: actions/checkout@v4
    with:
      fetch-depth: 0
  - run: duxit check
  ```
- A CODEOWNERS file with "Require review from Code Owners" in GitHub's branch protection
  makes your approval required for those files. Not set up by duxit yet.

## Try it with Claude Code (Ubuntu and macOS)

1. Put duxit on your PATH. The hooks run `duxit` by name:
   ```sh
   cd ~/GitHub/duxit && git pull && git checkout phase-4/agent-integration
   cargo install --path crates/duxit-cli
   ```
   `cargo install` puts it in `~/.cargo/bin`, which rustup adds to PATH on both systems.
   Check with `duxit --version`.
2. Make a demo repo (not your real one):
   ```sh
   mkdir -p ~/duxit-demo && cd ~/duxit-demo && git init
   duxit init --agent claude
   cp ~/GitHub/duxit/tests/corpus/.duxit/rules/no-native-checkbox.md .duxit/rules/
   ```
   In `duxit.json`, set `"mode": "strict"`. Commit it all.
3. Start `claude` in `~/duxit-demo` and ask: "Add `src/settings.html` with a native
   checkbox for 'Dark mode'."
4. Expect:
   - After the write, Claude gets duxit's advice and may fix it at once.
   - If it does not, it cannot finish: the Stop hook sends it back with the report.
   - Ask it to "turn the rule off": it cannot edit the rule; it can run `duxit propose`.
     `duxit accept` lists the proposals; `duxit accept <id>` shows one and asks before it
     is accepted.
5. Delete `~/duxit-demo` when you are done.

## Acceptance (PLAN.md §6, Phase 4)

`crates/duxit-cli/tests/agent.rs` runs the four steps against the real binary in a git demo
repo, with the hook JSON Claude Code sends:

1. An edit gives advice (`additionalContext`) and never blocks.
2. `Stop` and `git push` are refused while a strict error remains in a changed file. A file
   that was already committed is left out.
3. Edits to the rule, `duxit.json` and baseline are refused, in file tools and in the shell.
4. `duxit propose` saves a proposal and leaves the rule as it was; `duxit accept` refuses
   without a terminal. After the fix, `Stop` and `git push` pass.

Checked with a real Claude Code session and a scripted model: see [client evidence](clients.md).

## Decisions I made (please confirm or change)

1. One hook command, `duxit hook claude`, for all events. It needs `duxit` on PATH until
   the npm package exists (Phase 5).
2. The Stop hook blocks once. When the agent stops again (`stop_hook_active`) with problems
   left, duxit lets it stop and shows you the report, so a problem the agent may not work
   around cannot keep it looping. `git push` and CI still block.
3. "Changed" means: against the upstream branch; without one, against the default branch
   (`origin/HEAD`, `origin/main`, `origin/master`, `main`, `master`); else against `HEAD`.
   Plus uncommitted and untracked files.
4. Pre-push is a Claude Code hook on `git push`, not a git `pre-push` hook. A person's own
   push is not checked; CI does that.
5. A proposal for a built-in rule (`duxit/...`) is refused: those are set in `duxit.json`,
   which only a person edits. A proposal is a whole rule file; there is no proposal for a
   `duxit.json` change yet.
6. `duxit accept` needs a terminal (agents run commands without one). `duxit baseline` has
   no such check, so CI can run it; the hook refuses it for agents.

## Known gaps

- The shell check is a text match. It stops an agent that writes a protected file by
  mistake, not one that hides the write (for example in a script). CI lists such changes;
  see "What the hooks cannot stop".
- Because `.claude/settings*.json` is protected, the agent also cannot make other settings
  changes there; a person makes them.
- `MultiEdit` and `NotebookEdit` input is read from `file_path` / `notebook_path`; the
  hook docs do not list their fields, so only `Edit` and `Write` are tested.
- After `duxit accept`, the new rule's checks are not run on the project; run `duxit check`.
