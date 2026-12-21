# Release notes

## Unreleased

Add the [OpenCode project plugin](docs/opencode.md) for guarded writes, edit feedback and push checks.

Add [Cline workspace hooks](docs/cline.md) for edit advice, protected files and shell checks.

Add [Windsurf Cascade hooks](docs/windsurf.md) for protected writes, edit reports and pushes.

Add experimental [Antigravity CLI hooks](docs/antigravity.md) for agy.

Add [GitHub Copilot hooks](docs/copilot.md) for CLI, VS Code and cloud agent sessions.

`duxit init --agent cursor` adds project hooks for protected files, edit
feedback, pushes and one strict-mode follow-up. See [Cursor setup](docs/cursor.md).

## 0.3.0

`duxit init --agent gemini` installs project hooks for edit feedback,
protected files, stop checks and pushes. See [Gemini CLI setup](docs/gemini.md).

`duxit init --agent codex` installs project hooks for patch feedback,
protected files, stop checks and pushes. See [Codex setup](docs/codex.md).

`duxit init --mcp` registers the read-only server in the project's `.mcp.json`.
Combine it with `--agent claude` to install hooks at the same time.

`duxit mcp --allow-proposals` lets agents submit tested Markdown rules for
human review. The default server stays read-only. Fixture file paths now
reject colons on every platform to exclude Windows drive paths and streams.

Editors can request `source.fixAll.duxit` to apply all compatible safe fixes
in the current file, including unsaved edits. See [editor setup](docs/lsp.md).

New projects enable eight additional warnings through the built-in
`@duxit/standard-rules` plugin. Existing projects can add it to `plugins`
in `duxit.json`. JSX numeric and boolean literals now participate in value
selectors, so existing custom rules may also match these attributes.

## 0.2.0

Interactive `duxit check` reports group findings by file with severity labels,
source and rule links, safe fix counts and a breakdown of frequent rules.
Use `--format text` to keep the previous layout.

Svelte components now participate in element, call, import and stylesheet checks,
including expressions in conditional, loop and await blocks.

Vue single-file components now participate in element, call, import and
stylesheet checks. Existing projects can see new findings inside `.vue` files.

Element selectors now also check JSX in `.js`, `.mjs` and `.cjs` by default and when included by explicit file globs.

React projects can now check `.jsx` and `.tsx` files with existing template,
call and import rules. Add the new extensions to any explicit rule file globs.

Duxit now checks `.js`, `.mjs` and `.cjs` files, including calls inside JSX
expressions. Existing projects using `@duxit/angular` can see new findings
from `no-join-comma` and configured restricted imports.

Folder scans skip `node_modules` even without a `.gitignore`. Pass a file or directory directly, or set
`"includeNodeModules": true` in `duxit.json` to restore normal ignore rules.

**Before upgrading**, review committed JavaScript bundles. To avoid checking
minified or third-party code, add the relevant paths to `ignore` in `duxit.json`.
See the [example configuration](README.md#upgrading-an-existing-project).
