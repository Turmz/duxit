# Editor support: `duxit lsp`

`duxit lsp` is a Language Server on stdin/stdout (PLAN.md decision 9, v1). It runs in each
editor and:

- shows duxit's problems while you type in `.js`, `.mjs`, `.cjs`, `.jsx`, `.tsx`, `.vue`, `.svelte`, `.ts`, `.html`, `.scss` and `.css` files,
  from the unsaved text, with the rule id as the code and a link to the rule;
- offers each safe fix (rules with `fix: safe`, such as px → rem) as a quick fix;
- shows **Review only (not applied)** with the original and proposed text
  in the diagnostic. Each side shows up to 120 escaped characters, followed
  by `… [truncated]` if there is more. These previews stay out of quick fixes and Fix All.
  For example, converting `14px` to `0.875rem` preserves the size at the
  default root. Increasing it to `1rem` still needs a layout check.
- respects `duxit.json` (`ignore`, rule settings, mode) and the baseline;
- loads the project again when `duxit.json`, a file in `.duxit/rules/`, the baseline or an
  `.xlf` file changes (it asks the editor to watch them), and checks every open file again
  when you save, so cross-file rules (i18n ids, tokens) stay up to date;
- binds each quick fix to the document version it came from, when the editor supports it,
  so an old fix never edits moved text;
- shows a broken `duxit.json` or rule file as a problem at the top of the open file.

Files outside a folder with `duxit.json` get no problems.

Severity follows the `edit` phase: in advisory mode every problem is a warning; in strict
mode, error rules show as errors.

## VS Code and Cursor

The extension is in `editors/vscode`. It is not on the Marketplace yet: install the
`.vsix` file. The steps are the same on Ubuntu and macOS.

1. Get `duxit.vsix`, either:
   - from CI: open a green run of the PR or of master on GitHub (Actions tab), and download
     the artifact `duxit-vscode` (a zip with `duxit.vsix`), or
   - build it: `cd editors/vscode && npm ci && npm run package`.
2. Install it: `code --install-extension duxit.vsix` (Cursor: `cursor --install-extension
   duxit.vsix`). On macOS, if `code` is not found, run "Shell Command: Install 'code'
   command in PATH" from the Command Palette first, or use Extensions view → `...` →
   "Install from VSIX...".
3. Make duxit available. For each workspace folder, the extension runs, in this order: the
   `duxit.path` setting, `node_modules/.bin/duxit` in that folder or a folder above it
   (`npm i -D @duxit/cli`), else `duxit` on PATH
   (on Windows, `duxit.exe` itself, which a global npm install does not put there). Each folder of a
   multi-root window gets its own
   server. Until the first npm release, build it (`cargo build --release` in this
   repo) and set `duxit.path` to `/path/to/duxit/target/release/duxit`.

"duxit: Restart server" in the Command Palette starts the servers again, for example after
you rebuild duxit. Changing `duxit.path` restarts them too.

### Fix all safe problems in the current file

In the Command Palette, run **Source Action...** and choose **Fix all safe Duxit
problems**. The action uses the unsaved document and includes fixes outside the
selection. Like `duxit check --fix`, it skips overlapping edits. It appears only
when the file has a safe fix.

To run just Duxit's safe fixes on explicit saves, add this to `settings.json`.

```json
{
  "editor.codeActionsOnSave": {
    "source.fixAll.duxit": "explicit"
  }
}
```

This requires a Duxit binary built with the fix-all action. The published 0.2.0
binary supports individual quick fixes only.

## Neovim (0.11 or newer)

```lua
vim.lsp.config('duxit', {
  cmd = { 'duxit', 'lsp' }, -- or the full path to node_modules/.bin/duxit
  filetypes = { 'typescript', 'html', 'htmlangular', 'scss', 'css' },
  root_markers = { 'duxit.json' },
})
vim.lsp.enable('duxit')
```

## Helix

In `~/.config/helix/languages.toml` (same path on Ubuntu and macOS). Keep the servers you
already use in each list:

```toml
[language-server.duxit]
command = "duxit"
args = ["lsp"]

[[language]]
name = "typescript"
language-servers = ["typescript-language-server", "duxit"]

[[language]]
name = "html"
language-servers = ["vscode-html-language-server", "duxit"]

[[language]]
name = "scss"
language-servers = ["vscode-css-language-server", "duxit"]

[[language]]
name = "css"
language-servers = ["vscode-css-language-server", "duxit"]
```

## Tests

- `crates/duxit-cli/tests/lsp.rs` runs `duxit lsp` over real stdio: diagnostics with UTF-16
  columns, a quick fix, unsaved changes, `ignore`, and a broken `duxit.json`.
- CI (`npm install` jobs, Ubuntu, macOS and Windows) packages the extension, installs the
  `.vsix` in a real VS Code 1.91.0 with a clean profile, the oldest version it supports
  (`editors/vscode/test/`). It checks that the installed package is the one that runs, waits for a
  diagnostic, applies the quick fix, checks that the problem is gone, restarts the server and
  applies two safe fixes while leaving the input font preview in place.

### Edit latency

`node test/run.js <duxit> latency` in `editors/vscode` opens a workspace of 3,000 files and
types 40 edits in each of two files: a stylesheet of 1,000 rules, whose problems need no other
file, and a template, whose translation ID is looked up in the workspace. It packages and installs
the extension first. It measures from the edit until VS Code shows the changed problems. CI prints the numbers on each OS and sets no limit, because shared
runners vary. An edit without an answer in 10 seconds fails.

Linux x64 dev container, 2026-12-24:

| Measured | Median | Slowest |
| --- | --- | --- |
| VS Code 1.91.0, stylesheet | 260 ms | 315 ms |
| VS Code 1.91.0, template | 258 ms | 260 ms |
| `duxit lsp` alone, the same stylesheet | 5 ms | 7 ms |
| `duxit lsp` alone, a template in the same workspace | 3 ms | 6 ms |

About 250 ms of the VS Code rows is a wait in VS Code's language client library. It delays
changes for a server that takes the whole text of each change, as `duxit lsp` does. The CLI benchmark (one file, process start included) is
separate, in `crates/duxit-cli/tests/cli.rs`.

## Known gaps

- Neovim and Helix setups are written from their documentation; they are not tested.
- The extension is not on the VS Code Marketplace or Open VSX yet. The listing is ready: see
  [publish the extension](release.md#publish-the-vs-code-extension-owner). It is not bundled
  (410 files, 880 KB).
- `duxit lsp` takes the whole text of each change. Taking only the changed part (incremental sync)
  would remove the 250 ms wait in VS Code.
- Each change checks the whole file again. See [edit latency](#edit-latency).
- No "ignore this problem" quick fix yet.
- On Windows the extension runs `node_modules/@duxit/cli-win32-<arch>/duxit.exe` (see
  `docs/windows.md`).
