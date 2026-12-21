# Release notes

## Unreleased

- Template rules now match classes, IDs, attribute operators, combinators,
  `:empty`, `:first-child`, `:not()` and `:has()`. Unsupported pseudo-classes
  report an error. JavaScript rules can follow element parents and children.
- Add [patterns](docs/patterns.md) for CSS and SCSS at-rules and declarations,
  script template literals and member references. Calls support constructors,
  named receivers, identifiers, booleans and wildcards in static strings.
  Import rules support module globs and named imports.
- Review existing patterns that contain stars in quoted call arguments or
  module specifiers. Stars now act as wildcards. A dot in a tag selector
  introduces a class test.

- Agent push checks use the committed configuration, ignore patterns,
  Markdown rules and baseline. Local changes still guide editing and
  completion. External plugins use the installed packages.

- Preview review-only changes in terminal and JSON reports. The small input
  font rule suggests `1rem` for literal stylesheet sizes. JavaScript rules can
  opt in with `fix: patch`. These suggestions never run under `--fix`.

- Publish the CLI’s config and rule schemas on duxit.dev so editors can
  validate a freshly generated `duxit.json` without manual setup.
- Agent push checks read translations, SCSS imports, TypeScript path aliases
  and sibling components from the same commit as the outgoing files. Local
  edits to those dependencies can no longer hide or create a push error.

## 0.4.0

Duxit adds six opt-in coding agent integrations. Run `duxit init --agent <name>`
yourself in the project root and review the generated files before enabling them.
Use `npx duxit` for a local npm installation. Existing projects can upgrade
without changing `duxit.json`.

| Agent | Setup name | What to expect |
| --- | --- | --- |
| [Cursor](docs/cursor.md) | `cursor` | Edit advice and one follow-up for blocking errors in strict mode. |
| [GitHub Copilot](docs/copilot.md) | `copilot` | Project hooks for Copilot CLI, VS Code and the cloud agent. |
| [Antigravity CLI](docs/antigravity.md) | `antigravity` | Experimental feedback on Git changes before the next model call. |
| [Windsurf Cascade](docs/windsurf.md) | `windsurf` | Protected writes and shell checks, with post-edit reports for the user. |
| [Cline](docs/cline.md) | `cline` | Workspace scripts for edit feedback, command batches and completion tools. |
| [OpenCode](docs/opencode.md) | `opencode` | A local plugin that appends findings to edit results and warns when the parent session goes idle. |

Duxit protects the new hook and plugin files across agents. In strict mode,
recognized pushes can be blocked when outgoing commits contain new errors.
Cline skips Git checks when multiple workspace roots make the target ambiguous.
Keep `duxit check` in CI for tools and clients that can bypass hooks.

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
