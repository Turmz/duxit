# duxit

**Fast checks for JavaScript, TypeScript, Angular, React, Vue, Svelte, CSS and SCSS.**

duxit (Latin *dux*, "guide") is one Rust binary that checks scripts,
templates and styles together, including inline Angular templates and single-file components.
Your rules and their checks live together in one Markdown file, so people and agents see
*why* a check fired.

## Try without adding a dependency

From the project root, run `init` once if you do not have a `duxit.json`.
It creates the config and a folder for local rules.

```sh
npx --yes @duxit/cli@latest init
npx --yes @duxit/cli@latest check
```

## Install in a project

```sh
npm i -D @duxit/cli
npx duxit init
npx duxit check
```

Runs on Linux, macOS and Windows (x64 and arm64). No Node process runs the checks: npm only
installs the binary.

The generated `duxit.json` links to the [config schema](https://duxit.dev/schema/v0.json)
for editor suggestions and validation. The [rule schema](https://duxit.dev/schema/rule.v0.json)
describes the YAML front matter in Markdown rules.

## Terminal report

![Duxit groups a blocking error and two fixable warnings by file](docs/terminal.svg)

This project uses the plugins `@duxit/angular` and `@duxit/no-px`.

Run `duxit check` in a terminal to group findings by file. The report shows
the most severe findings first within the cap. The totals and most frequent
rules cover the full check. Use `--cap 0` to see every finding.

**Review only (not applied)** marks a suggestion that needs a decision. For example, an
input with `font-size: .875rem` gets a preview of `1rem`. Check the layout
before making that change. `--fix` applies only safe edits and reports any
remaining suggestions against the updated file. Editor diagnostics, MCP
and post-edit hooks show the same preview. Editor Fix All skips it.

In terminals with OSC 8 support, Ctrl-click (Cmd-click on macOS) a file name or
line and column to open the source. Click a rule ID to open its definition.
Local VS Code and Cursor links target the exact location. On Ubuntu and macOS, links in
the terminal of a JetBrains IDE target the line. The Reworked terminal needs version 2026.2.2 or newer.
In an older version, select the Classic engine in the terminal settings. Other terminals use file
links by default and may open at the top. To choose an editor in a standalone
terminal on Ubuntu or macOS, run one of these commands.

```sh
DUXIT_EDITOR=vscode npx duxit check
DUXIT_EDITOR=cursor npx duxit check
DUXIT_EDITOR=jetbrains npx duxit check
```

`jetbrains` is for the terminal inside a JetBrains IDE. Set `DUXIT_EDITOR` too if you
started one editor from the terminal of another and the links open the wrong one.

- Duxit skips terminal hyperlinks in SSH, WSL and container sessions and when
  VS Code sets `VSCODE_IPC_HOOK_CLI`. If only that variable is set locally,
  choose an editor explicitly to enable links. Use `--format text` for native editor
  detection of `path:line:column`.
- `DUXIT_EDITOR=off` disables hyperlinks. `NO_COLOR=1` disables terminal escapes.
- `--format text` keeps compact `path:line:column` output with rule explanations.
  Pipes, CI, detected agent sessions and the `edit` and `done` phases use this
  format by default. Use `--format pretty` to request grouped output explicitly.
- `duxit explain <rule-id>` prints the rule details. To apply safe fixes, add `--fix`
  to the same command, keeping any paths and `--changed`. Hooks, JSON and GitHub annotations keep their existing formats.

## Why

- **One tool for scripts, templates and styles.** ESLint sees JS and TS, Stylelint sees SCSS, and Angular
  templates fall between them. duxit reads them all.
- **Checks across files.** A template uses an i18n `@@id` that is missing from your `.xlf`
  file. SCSS uses a `--token` that nobody defines. duxit sees it.
- **The rule and its check in one file.** A rule is Markdown: the "why" for people and
  agents, the check, and `fail` / `pass` examples that test it.
- **Made for agents.** Short output with a cap, the reason for every problem, safe fixes, and
  hooks so an agent's work and your CI run the same checks.

## JavaScript

With `@duxit/standard-rules` enabled, duxit checks `.js`, `.mjs` and `.cjs` files for
`no-join-comma` and configured restricted imports. `@duxit/no-px` adds px in inline styles. The existing `ts.call` and
`ts.import` patterns work in JavaScript too. If a rule lists `files`, add the
JavaScript globs you want, for example `["**/*.ts", "**/*.js", "**/*.mjs", "**/*.cjs"]`.

Duxit parses `.mjs` as ES modules and `.cjs` as CommonJS. For `.js` it detects
script or module syntax from the source. It does not read the package.json `type`
field. A top-level `return` needs the CommonJS parser (`.cjs`).

Duxit also runs element selectors on JSX in `.js`, `.mjs` and `.cjs` files.
Place `{/* duxit-ignore demo/native: reason */}` above a JSX tag to suppress a finding.

## React (JSX and TSX)

Duxit discovers `.jsx` and `.tsx` files and checks calls, imports and JSX opening
tags. Existing `template.element` selectors work in both. If a rule specifies
`files`, add `**/*.jsx` and `**/*.tsx` to include them. Use `fail jsx` and
`pass tsx` fences to test rules.

JSX tag and prop names are case-sensitive. Component string values match exactly unless a selector uses the `i` flag. For example, `input[type=checkbox]`
matches `<input type="checkbox" />` and `<input type={'checkbox'} />` but
leaves `<Input type="checkbox" />` alone. A dynamic prop such as `type={kind}`
matches `input[type]` only. Duxit does not evaluate spreads or resolve values
at runtime.

### Upgrading an existing project

Folder scans skip `node_modules` by default, even if `.gitignore` re-includes
a package. If you check dependencies, set `"includeNodeModules": true` at the
top level of `duxit.json` to restore normal ignore rules. For a one-off check,
pass the directory or file directly, e.g. `duxit check packages/web/node_modules`.

Folder scans also skip files that `.gitignore` names and folders that start with
a dot. To check one, such as `.vitepress` or `.storybook`, name it too:
`duxit check . docs/.vitepress`.

Folder scans and `--changed` skip minified files, such as `app.min.js` and `site.min.css`. To check one,
name it. Other committed bundles and third-party files can slow checks and trigger new
errors in strict mode. Add them to the top-level `ignore` list in `duxit.json`:

```json
{ "ignore": ["vendor/**"] }
```

## Vue single-file components

Duxit checks `.vue` files in place. It reads HTML templates, JavaScript and
TypeScript scripts (including `<script setup>`), and CSS and SCSS style blocks.
Locations and safe fixes refer to the original component.

- Component selectors match both `UiCheckbox` and `ui-checkbox`, and bound props
  match both `:modelValue` and `:model-value`.
- Match directives as written, for example `template.element: input[:checked][@change]`
  or `template.element: section[v-if]`. The long form `v-bind:checked` and shorthand
  `:checked` are distinct attribute names.
- Use `ts.call` in interpolations, directive expressions and scripts, and
  `ts.import` for script imports. Add `**/*.vue` to explicit rule globs.
- Test a whole component in a `fail vue` or `pass vue` fixture.

Duxit skips expressions in `v-pre` subtrees. External `src` references are not followed. Duxit skips unsupported block
languages such as Less. It does not evaluate dynamic bindings.

## Svelte components

Duxit checks markup, JavaScript and TypeScript scripts, and CSS and SCSS styles
in `.svelte` files. It checks calls inside expressions, including `{#if}`,
`{#each}` (including keys), `{#await}` and event handlers.

Use `template.element` with the names as written, such as `input[bind:checked]`
or `Button[onclick]`. The shorthand `{name}` matches `[name]`. String literals
support value comparisons. Dynamic values support presence checks only, and
Duxit does not infer prop names from spreads.

Add `**/*.svelte` to explicit rule globs and use `fail svelte` and `pass svelte`
for whole-component fixtures. Duxit does not run preprocessors or follow external
`src` references.

## A rule

`.duxit/rules/no-native-checkbox.md`:

````md
---
id: acme/no-native-checkbox
severity: error
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte"]
message: Use `ui-checkbox`, not a native checkbox.
---
Use `ui-checkbox`, never a native checkbox, so styling and accessibility stay the same
across the app.

```check
template.element: input[type=checkbox]
```

```fail
<input type="checkbox">
```

```pass
<ui-checkbox [(checked)]="remember" />
```
````

`npx duxit test-rules` runs every `fail` and `pass` example. Rules can also be small
JavaScript functions, and rules can come from npm packages (`"plugins"` in `duxit.json`).

See the [pattern reference](docs/patterns.md) for selectors such as
`form:not([(ngSubmit)])` and `label:has(input)`, script patterns for
imports, calls, members and template literals, and CSS and SCSS checks.
JavaScript rules can navigate from an element to its parent and children.

### Generated files

If a rule needs generated tokens or translations, [declare its inputs](docs/rules.md#generated-inputs)
with `requires`. A missing file produces one problem with an optional build
command. Duxit never runs the command. Build the inputs before checking or
recording a baseline in CI. See the [tested token rule](docs/examples/generated-tokens.md).

## Built in

New projects start in advisory mode with the 16 rules of `@duxit/standard-rules`.
`duxit init` also adds the 3 rules of `@duxit/angular` if a `package.json` in the folder
or above it lists `@angular/core`. No extra npm packages are needed. In an existing
project, set the plugins in `duxit.json`.

```json
{
  "plugins": ["@duxit/standard-rules", "@duxit/angular"]
}
```

`@duxit/standard-rules` covers hover on touch screens, reduced motion, lists for people,
keyboard navigation, small input text, page zoom, obsolete markup, JavaScript links, theme colors, translation markers, legacy animations and
[restricted imports](docs/rules.md#standard-rules).
For example, `<button aria-hidden="true">Save</button>` is still reachable by keyboard
but hidden from screen readers. Remove `aria-hidden` to expose the control.

`@duxit/angular` has three rules: `duxit/i18n-id-exists`, `duxit/no-legacy-control-flow`
and `duxit/no-menu-role-without-keys`. See [docs/rules.md](docs/rules.md).

To use `rem` in place of px, add `@duxit/no-px`. Its one rule,
[`duxit/no-px`](docs/rules.md#px-sizes), is an error, and `--fix` converts exact values.

For 39 opt-in design checks and a visual review checklist for agents, add
[`@duxit/unslop`](docs/unslop.md) to your plugins.

## Review questions

Put Markdown questions in `.duxit/review/*.md` to ask agents about specific
files after edits and through MCP. See [review questions](docs/review.md)
for a view model checklist and an optional rule that checks for a test file.

## Where it runs

| Where | How | Docs |
|---|---|---|
| Terminal and CI | `duxit check`, `--changed`, `--format json` | `duxit --help` |
| Existing code | `duxit baseline` keeps existing findings at warning level. New errors block in strict CI. | [Adoption guide](docs/adoption.md) |
| Antigravity CLI | `duxit init --agent antigravity` adds experimental project hooks for agy. | [Antigravity setup](docs/antigravity.md) |
| Claude Code | `duxit init --agent claude` installs hooks. Add `--mcp` to register the read-only server too. | [phase 4](docs/phase-4.md) |
| Cline | `duxit init --agent cline` adds workspace scripts for edits, shell commands and completion tools. | [Cline setup](docs/cline.md) |
| Codex | `duxit init --agent codex` adds project hooks for patches, completion and pushes. Review them in `/hooks`. | [Codex setup](docs/codex.md) |
| Cursor | `duxit init --agent cursor` adds project hooks for agent edits, shell commands and completion. | [Cursor setup](docs/cursor.md) |
| Gemini CLI | `duxit init --agent gemini` adds project hooks for edits, completion and pushes. Review them in `/hooks`. | [Gemini CLI setup](docs/gemini.md) |
| GitHub Copilot | `duxit init --agent copilot` adds CLI, VS Code and cloud agent hooks. | [Copilot setup](docs/copilot.md) |
| OpenCode | `duxit init --agent opencode` installs a local plugin for edits, shell checks and idle warnings. | [OpenCode setup](docs/opencode.md) |
| Windsurf Cascade | `duxit init --agent windsurf` adds write and shell checks with post-edit reports. | [Windsurf setup](docs/windsurf.md) |
| Editors | `duxit lsp` and a VS Code extension: problems as you type, quick fixes and fix all | [docs/lsp.md](docs/lsp.md) |
| AI agents | `duxit mcp`: the rules for a file, a rule's text, a check of unsaved text, optional rule proposals | [docs/mcp.md](docs/mcp.md) |
| GitHub | `uses: Turmz/duxit@master`: problems as notes on the pull request | [docs/github-action.md](docs/github-action.md) |

Agent push checks use committed files, config, ignores, project rules and
baselines. Edit and completion checks use your workspace. External plugins
come from the [local installation](docs/phase-4.md#cross-file-checks-on-push).

## Status

[npm package](https://www.npmjs.com/package/@duxit/cli) · [Release notes](CHANGELOG.md) · [Compatibility policy](docs/compatibility.md) · [Roadmap](PLAN.md) · [Windows guide](docs/windows.md)

## Support

If duxit helps you, you can [buy me a coffee](https://buymeacoffee.com/turmz). ☕

## License

[MIT](LICENSE)
