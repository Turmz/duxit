# Release notes

## Unreleased

Bug fixes only.

- `duxit check --fix` no longer breaks styles in two cases. It leaves the `initial-value` of
  an `@property` alone, because `rem` is not valid there. It also keeps px in a stylesheet
  that changes the root font size (`html { font-size: 62.5% }`), unless `base` in
  `duxit.json` says what a rem is. Duxit looks for this only in the same file: set `base` if
  another file changes the root font size.
- `duxit check --changed` no longer finds nothing when git has `diff.relative` on. In a git
  hook of a linked worktree, it no longer reports files that did not change. If git fails,
  Duxit now says so.
- The agent hooks also check `git -C <folder> push` and `git -c <setting> push`, and refuse
  `npx @duxit/cli accept` and `npx duxit@latest accept`, also for `baseline` and `init`.
- The stop hooks no longer fail in a project that is not in a git repository.
- `duxit check | head` no longer prints a crash message. It exits with 141, like other commands.
- `duxit.json` and the other JSON files that Duxit reads can start with a byte order mark.
- `duxit/i18n-id-exists` and other rules that read project files skip `node_modules`, also
  without a `.gitignore`. A glob that names `node_modules` still reads it.
- `duxit init --agent claude` checks `.claude/settings.json` before it creates `duxit.json`.
- `duxit mcp` resolves `..` in a path whose folder does not exist yet.
- The GitHub Action reads all lines of a multi-line `args`, not only the first.
- `duxit/reduced-motion` accepts `none` and `paused` in capitals.

## 1.0.0

The first stable release. From here on, the [compatibility policy](docs/compatibility.md)
applies: a 1.x upgrade keeps your commands, settings, rule IDs and baseline working.

**If you come from 0.6.0,** follow the [upgrade guide](docs/migration.md#from-060). The main
changes, with details in the notes for [rc.1](#100-rc1), [rc.2](#100-rc2) and [rc.3](#100-rc3):

- General rules moved out of `@duxit/angular`: `duxit/no-px` to `@duxit/no-px`, and four
  others to `@duxit/standard-rules`. Check `plugins` in `duxit.json`.
- Six new rules, all warnings, and far fewer false syntax errors in Vue, Svelte, React,
  Angular and Sass projects.
- JavaScript rules run about three times faster.
- A file that crashes a parser no longer stops the check, and every report says how many
  files were not fully checked.

The [release checks](docs/release.md#checks-for-100) list what was run and the known limits.

### New since 1.0.0-rc.3

- **Breaking:** `duxit/no-px` is now a plugin of its own, and `duxit init` does not turn it on.
  To keep the rule, add `@duxit/no-px` to `plugins` in `duxit.json`. Its ID, settings, fix and
  baseline entries stay the same. **Without the plugin, `duxit-ignore duxit/no-px` comments
  block:** they give a `duxit/invalid-ignore` error, which a baseline does not record. See the
  [upgrade guide](docs/migration.md#from-060).
- If a setting, a `duxit-ignore` comment or `duxit explain` names a built-in rule that is not
  loaded, the message names its plugin.
- Folder scans and `duxit check --changed` skip minified files, such as `app.min.js` and
  `site.min.css`. To check one, name it: `duxit check app.min.js`.
- Fewer false syntax errors, found on 21 more public projects:
  - HTML with front matter or template code, as in Jekyll, Hugo, Django and Twig:
    `<body{% if dark %} class="dark"{% endif %}>`. Duxit skips the template code.
  - HTML without the closing tags that the standard makes optional, such as `<li>a<li>b`.
    A missing `</div>` is still an error.
  - `:host-context(.a .b)` in Angular styles.
- `duxit/hover-needs-fallback` no longer reports a hover that only dims or hides, such as
  `opacity: 0.8`, unless the file also hides something with `opacity: 0`.

## 1.0.0-rc.3

The third release candidate for 1.0.0. Install it with `npm i -D @duxit/cli@next`:
`@duxit/cli` alone still gives the last stable release. If you come from 0.6.0,
read the notes for [1.0.0-rc.2](#100-rc2) and [1.0.0-rc.1](#100-rc1) too. The [release
checks](docs/release.md#release-candidate) list what was run and the known limits.

- **Six new rules, all warnings.** They do not block, also not in strict mode. Run
  `duxit baseline` to accept the current findings, or turn a rule off with `"off"`.
  - In `@duxit/standard-rules`: `duxit/click-needs-button`, `duxit/icon-button-name` and
    `duxit/img-alt`, for people who use a keyboard or a screen reader.
  - In `@duxit/unslop`: `unslop/no-screen-height`, `unslop/no-arbitrary-z-index` and
    `unslop/visible-focus`.
- JavaScript rules run about three times faster: Duxit keeps the engine and the compiled
  rule between files. A rule that changes a built-in object, such as `String.prototype`,
  can now see that change in a later file.
- `duxit mcp` and `duxit lsp` print one line when a person starts them in a terminal, to
  say that they are waiting for a client. Agents and editors see no change.
- On Ubuntu and macOS, the links in `duxit check` open the file at the line of the problem
  in the terminal of WebStorm and other JetBrains IDEs.

## 1.0.0-rc.2

The second release candidate for 1.0.0. Install it with `npm i -D @duxit/cli@next`:
`@duxit/cli` alone still gives the last stable release. If you come from 0.6.0,
read [the notes for 1.0.0-rc.1](#100-rc1) too. The [release
checks](docs/release.md#release-candidate) list what was run and the known limits.

- **Breaking: five general rules moved from `@duxit/angular` to
  `@duxit/standard-rules`:** `no-px`, `no-join-comma`, `hover-needs-fallback`,
  `reduced-motion` and `no-restricted-import`. Their IDs, settings, baselines and
  ignore comments stay the same.
  - With both plugins on, as `duxit init` wrote before, nothing changes.
  - With only `@duxit/angular`, add `@duxit/standard-rules`. Otherwise these rules
    stop running.
  - With only `@duxit/standard-rules`, the five rules are new, and `no-px` blocks in
    strict mode. To turn one off, set `"duxit/no-px": "off"`.
- `duxit init` adds `@duxit/angular` only if a `package.json` in the folder or
  above it lists `@angular/core`.
- Fewer false syntax errors, found on [12 more public
  projects](docs/triage.md#twelve-new-projects-december-2026): PostCSS mixins with
  a parameter, as in Mantine (`@mixin smaller-than $size`), Svelte `{#each}`
  without `as`, with a default or with `satisfies`, a plain `<` in Angular and
  Vue text, an empty `:deep()`, and Sass in `::highlight()`.
- `duxit check --fix` now converts half pixels: `.5px` becomes `0.03125rem`.
- A rule in `duxit.json` can be only a severity: `"duxit/no-join-comma": "off"`.
- `duxit/no-px` has a new option, `allowProperties`, to allow px only in chosen
  properties: `["border", "outline"]`. `allow` works as before.
- **May find new problems.** `duxit/no-px` also checks inline styles in scripts:
  `{ style: "margin-top:12px" }`, `el.style.marginTop = "12px"` and JSX
  `style={{ marginTop: "12px" }}`. In strict mode these block. Fix them, or
  run `duxit baseline`. Files named `*.spec.*` or `*.test.*` are now skipped.

## 1.0.0-rc.1

The release candidate for 1.0.0. Install it with `npm i -D @duxit/cli@next`:
`@duxit/cli` alone still gives the last stable release. From 0.6.0, no
finding changes in the [upgrade test](docs/migration.md#from-060) or on three
public Angular projects. The [release checks](docs/release.md#release-candidate)
list what was run and the known limits.

- Fewer false syntax errors in Vue, Svelte, CSS Modules, Sass with Tailwind and
  `.d.ts` files, found on [nine public
  projects](docs/triage.md#react-vue-and-svelte-december-2026). Such files are
  now fully checked, so they can show new findings.
- `duxit/hover-needs-fallback` skips scrollbar styles, and
  `duxit/reduced-motion` accepts `animation-play-state: paused`.
- Every report now says how many files were not fully checked, because of
  a syntax error or very deep nesting. It says so also when the cap, the
  baseline or an ignore comment hides the problem. The JSON report has it as `summary.notFullyChecked`. What blocks
  does not change. See [how to block on it](docs/rules.md#duxitsyntax-error).
- A broken Vue, Svelte, HTML or CSS file that crashes the parser, such as one
  that ends in a half-typed `{#each`, no longer stops the whole check. That
  file gives a `duxit/syntax-error`, and the others are checked. `duxit baseline`
  does not write a baseline until the file is fixed.
- Deeply nested files no longer crash Duxit. Before, about 4,000 nested
  functions or 10,000 nested tags stopped it, and an agent hook then gave no
  answer about a push.
- New experimental [ESLint plugin](docs/eslint.md): it shows Duxit's findings
  in ESLint. It runs the project's own `duxit` and has no rules. It is not on
  npm yet.
- New experimental command: [`duxit import`](docs/openpurpose.md) turns
  OpenPurpose guidelines that contain a check into rule proposals. Each rule
  needs a passing and a failing example, and a person still accepts it.
- `duxit accept` shows control characters in a proposal as text, so a proposal
  cannot hide a part of itself in the terminal.
- The VS Code extension has a store listing: an icon, a new README with a
  picture, and a statement that it is off in Restricted Mode. The README
  named the wrong npm package. It is `@duxit/cli`.
- Releases now run all six binaries on their own platform before publishing.
  Before, the arm64 Linux, x64 macOS and arm64 Windows binaries were only
  built. The release can be [rehearsed](docs/release.md#rehearse-a-release)
  without publishing, and is ready for npm Trusted Publishing.
- CI now installs the packaged VS Code extension instead of loading its
  source, and measures [edit latency](docs/lsp.md#edit-latency) in a
  workspace of 3,000 files.
- `duxit mcp` was [checked in Claude Code and Gemini CLI](docs/mcp.md#real-clients)
  against the CLI's findings.
- [Client evidence](docs/clients.md) records live sessions of Claude Code,
  Codex, Gemini CLI, Copilot CLI, OpenCode and Cline CLI, and lists the
  clients that were only tested with replayed events.

## 0.6.0

- The [upgrade guide](docs/migration.md) lists what changes from 0.4.2,
  with migration steps and rollback. A test checks a 0.4.2 project and its
  baseline against the findings 0.4.2 reported.

- The [compatibility policy](docs/compatibility.md) defines what 1.0.0
  will keep stable, how deprecations and default changes work, and which
  features are experimental: Antigravity CLI hooks and `@duxit/unslop`.
  `check`, `baseline` and `explain` print a note on standard error when a
  project enables Unslop, and so does `duxit init --agent antigravity`.

- The [JavaScript rule API](docs/rule-api.md) now documents which facts
  each file type gives, where locations point, how reports and fixes
  behave, and the execution limits. A contract test checks the facts,
  reports and fixes.
- Fewer false syntax errors, found on [real projects](docs/triage.md):
  Angular class bindings with Tailwind classes such as `[class.w-1/2]` or
  `[class.data-[state=open]:p-2]`, Tailwind at-rules such as `@apply` in CSS and
  SCSS, and a top-level `return` in a CommonJS `.js` file. Rules now
  check these files. In strict mode, new findings in them can block.
- **`duxit/no-join-comma` is now a warning, not an error.** On
  [real projects](docs/triage.md), most findings built text for developers.
  It no longer blocks strict checks. To keep it blocking, set
  `"rules": {"duxit/no-join-comma": {"severity": "error"}}` in `duxit.json`.
  It also no longer checks test files (`*.spec.*` and `*.test.*`).
- **Baselined `duxit/syntax-error` problems appear once as new.** Their
  fingerprint no longer includes the message, so later parser updates that
  only change the wording keep them baselined. By default they are warnings
  and do not block. If you set the rule to `error`, run `duxit baseline`
  after the upgrade and review the change.
- The first run after the upgrade rebuilds `.duxit/cache`, so facts that
  older parsers stored cannot cause false findings.
- The README bundle example also ignores `**/*.min.css`.
- A JavaScript rule that reports past the end of an ASCII file now gives
  `duxit/rule-error` instead of stopping Duxit.

## 0.5.1

- [`custom-property-defined`](docs/rules.md#design-tokens-in-styles-templates-and-scripts)
  now checks `var()` in custom property values such as
  `--button-color: var(--token)`, and in templates and scripts included
  by the rule's `files`. It recognizes uppercase `VAR()` and checks the
  fixed start of names built with `#{…}` or `${…}`.
- `sources` can include templates and scripts. The optional `readers`
  setting flags unknown properties set in templates or scripts that
  nobody reads. These checks can reveal existing mistakes. In strict
  mode, new error findings block completion, push and CI. Fix them,
  or run `duxit baseline` and review the changes.

## 0.5.0

- **Upgrade Duxit before adding `requires`.** Rule files with this field
  do not load in Duxit 0.4.2 or older. See the [generated token example](docs/examples/generated-tokens.md).
- Rules can declare required files and show a build command. Duxit never
  runs it. When configured `sources` for `custom-property-defined`
  or `files` for `i18n-id-exists` match nothing,
  Duxit now skips the rule and reports one [`duxit/missing-input`](docs/rules.md#duxitmissing-input)
  in place of the old note. This can block strict checks. Build inputs
  before checking in CI. An incomplete check leaves the baseline intact.
- Agent push checks prefer committed inputs and can read ignored build
  outputs when a glob has no committed match.

- `duxit/no-menu-role-without-keys` now recognizes handlers in components
  above a nested template, up to the project root. The default severity
  remains a warning.
- `custom-property-defined` now follows import-only files for explicit
  SCSS imports such as `@import 'theme.scss'`. This can clear false
  positives and reveal tokens defined only in the ordinary stylesheet.

- Editor diagnostics now show the original and proposed text for review-only
  suggestions. Quick fixes and Fix All still apply only safe changes.
  The CLI, MCP and post-edit hooks explicitly label unapplied previews.

## 0.4.2

- Add [review questions](docs/review.md) in `.duxit/review/*.md` to ask
  agents about specific files. Post-edit hooks and MCP show matching
  questions even on clean files. Questions never block a check.
- Share checklists through npm plugins. Plugins can ship `.duxit/review/`
  or select another folder with `duxit.review` in `package.json`.
- Require a matching test file with the opt-in `builtin: test-file-exists`
  check. Push checks use the outgoing commit. See the
  [example rule](docs/examples/test-file-exists.md).

## 0.4.1

### Rule patterns

- Match classes, IDs, attribute operators, combinators, `:empty`,
  `:first-child`, `:not()` and `:has()` in templates. Unsupported
  pseudo-classes now report an error when the rule loads.
- Navigate from an element to its parent and children in JavaScript rules.
- Check CSS and SCSS at-rules and declarations, script template literals
  and member references. Match constructors, named receivers, identifiers,
  booleans and string wildcards in calls. Match module globs and named imports.

**Before upgrading custom rules**, review dots in tag selectors and stars
in quoted call arguments or module specifiers. Dots introduce class tests
and stars act as wildcards. To keep matching `<ui.Input />`, change
`template.element: ui.Input` to `template.element: ui\.Input`.
Run `npx duxit test-rules` to check your fixtures.
See the [pattern reference](docs/patterns.md) for examples.

### Agent push checks

Push checks now read outgoing files, translations, SCSS imports, TypeScript
path aliases, sibling components and project policy from the same commit.
This includes configuration, ignores, Markdown rules and the baseline.
Edit and completion checks still use local changes. External plugins come
from the local installation.

### Suggestions and editor support

- Preview review-only suggestions in terminal and JSON reports. The small
  input font rule suggests `1rem` when it can assume a 16px root. JavaScript
  rules can opt in with `fix: patch`. Running `--fix` skips these suggestions.
- Editors can resolve the config and rule schemas on duxit.dev. A fresh
  `duxit.json` links to the config schema automatically.

### Publishing

The npm release workflow waits longer for newly published platform binaries
to become downloadable before publishing the CLI launcher.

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
