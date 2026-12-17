# Editor support: `duxit lsp`

`duxit lsp` is a Language Server on stdin/stdout (PLAN.md decision 9, v1). It runs in each
editor and:

- shows duxit's problems while you type in `.ts`, `.html`, `.scss` and `.css` files,
  from the unsaved text, with the rule id as the code and a link to the rule;
- offers each safe fix (rules with `fix: safe`, such as px → rem) as a quick fix;
- respects `duxit.json` (`ignore`, rule settings, mode) and the baseline;
- loads the project again when you save a file or change `duxit.json`, `.duxit/` or an
  `.xlf` file, so cross-file rules (i18n ids, tokens) stay up to date;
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
3. Make duxit available. The extension runs, in this order: the `duxit.path` setting,
   `node_modules/.bin/duxit` in the workspace or a folder above it (`npm i -D duxit`), else
   `duxit` on PATH. Until the first npm release, build it (`cargo build --release` in this
   repo) and set `duxit.path` to `/path/to/duxit/target/release/duxit`.

"duxit: Restart server" in the Command Palette starts the server again, for example after
you rebuild duxit.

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
- CI (`npm install` jobs, Ubuntu and macOS) packages the extension and runs it in a real
  VS Code (`editors/vscode/test/`): it waits for a diagnostic, applies the quick fix and
  checks that the problem is gone.

## Known gaps

- Neovim and Helix setups are written from their documentation; they are not tested.
- The extension is not on the VS Code Marketplace or Open VSX yet, and it is not bundled
  (409 files, 850 KB). Publishing needs publisher accounts and tokens (owner).
- Every keystroke checks the whole file again, with no delay. A check of one file is a few
  ms, so this is fine for now.
- No "ignore this problem" quick fix yet, and no "fix all" action.
- Unix paths only; Windows paths come with Windows binaries.
