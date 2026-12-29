# Phase 3: TS + SCSS rules and the cross-file index

Status: **built, waiting for review and the check on the owner's repo.** Date: 16 December
2026. Plan: PLAN.md §6, Phase 3 (decisions 8, 11, 11a, 15, 24, 25, 27).

## What is built

| Step (PLAN.md §6) | Where |
|---|---|
| 1. TS patterns: `ts.import`, `ts.call` (also in template expressions) | `duxit-core/src/pattern.rs`, `duxit-parsers/src/typescript.rs` (`module`), `template.rs` (`expressions`) |
| 2. SCSS parser integration, `@use/@forward/@import` resolution (relative, load paths, `node_modules`, `~`, tsconfig/Nx `paths`) | `duxit-parsers/src/scss.rs` (`stylesheet`), `duxit-core/src/index.rs` (`resolve_scss`) |
| 3. Index: custom properties per file and through imports, XLF ids, template↔component (`templateUrl`), on-disk cache | `duxit-core/src/index.rs`, `.duxit/cache/index.json` |
| 4. The rest of the §5 rules, each with fixtures | `duxit-core/plugins/angular/*.md`, `duxit-core/src/checks.rs`, `tests/corpus/.duxit/rules/known-op-token.md` |
| 5. Safe autofix (px → rem) and `duxit check --fix` | `checks.rs` (`no-px`), `engine.rs` (`apply_fixes`), `duxit-cli` |

## The 10 rules

Rule 1 is now in its own plugin, `@duxit/no-px`. Rules 3, 6, 7 and 8 are in `@duxit/standard-rules`. The others are still in
`@duxit/angular`. See [the current list](rules.md#standard-rules).

| # | Rule | Where | How | Default severity |
|---|---|---|---|---|
| 1 | `duxit/no-px` | plugin `@duxit/no-px` | `builtin: no-px`; options `allow`, `allowProperties`, `base` (16); safe fix | error |
| 2 | `duxit/no-legacy-control-flow` | plugin `@duxit/angular` | `template.element: *[*ngIf], *[*ngFor], ...` | error |
| 3 | `duxit/no-join-comma` | plugin `@duxit/standard-rules` | `ts.call: *.join(", ")`, in TS and template expressions | warning (error in 0.5.1 and earlier) |
| 4 | `duxit/i18n-id-exists` | plugin `@duxit/angular` | `builtin: i18n-id-exists`; option `files` (`**/*.xlf`) | error |
| 5 | `duxit/no-menu-role-without-keys` | plugin `@duxit/angular` | `builtin: menu-keys` | warning |
| 6 | `duxit/hover-needs-fallback` | plugin `@duxit/standard-rules` | `builtin: hover-needs-fallback`; option `properties` | warning |
| 7 | `duxit/reduced-motion` | plugin `@duxit/standard-rules` | `builtin: reduced-motion` | warning |
| 8 | `duxit/no-restricted-import` | plugin `@duxit/standard-rules` | `builtin: restricted-import`; option `paths` | error |
| 9 | `opticaal/no-native-checkbox` | project rule (corpus) | `template.element` (Phase 1) | error |
| 10 | `opticaal/known-op-token` | project rule (corpus) | `builtin: custom-property-defined`; options `prefix`, `sources` | error |

Each rule's prose (the "why"), options and fixtures are in its rule file. Rules 9 and 10 are
Opticaal rules, so they stay project rules until the plugin loader in Phase 5 (decision 11).

### Turning the plugin on

`duxit.json`:

```json
{ "plugins": ["@duxit/standard-rules", "@duxit/angular"] }
```

Both plugins are compiled into the binary. `duxit init` adds `@duxit/angular` only if a
`package.json` lists `@angular/core`.
Another plugin name gives a note and is skipped.

If a configured `files` option for `i18n-id-exists` or `sources` for
`custom-property-defined` matches no files, Duxit skips the rule with [`duxit/missing-input`](rules.md#duxitmissing-input). A `**` search skips git-ignored folders, so name a generated
file (for example a `dist` token file) by its folder or exact path.

Top-level `ignore` in `duxit.json`: globs of files that no rule checks, also when you name
them on the command line. Rule `ignore` lists still add to it per rule.

## Rule format additions

Check block targets (one per line):

```text
template.element: input[type=checkbox]       # Phase 1
ts.import: @angular/animations, @angular/router
ts.call: *.join(", ")                        # *.name(...) = a method call; name(...) = a function
builtin: no-px                               # a Rust check, set up by the rule's options
```

- `ts.import` matches a specifier and its subpaths, in `import`, `export ... from` and
  `import()`. In JavaScript it also matches direct `require("module")` calls with a
  static string. This is a syntax check, so a locally defined `require` also matches.
- See [script patterns](patterns.md#scripts) for named imports, globs, constructors,
  identifiers, string wildcards, template literals and member access.
  In templates `ts.call` checks interpolations, bound attribute values, `*ngIf` /
  `*ngFor` expressions, `@if` / `@for` / `@switch` / `@case` conditions and `@let` values,
  with pipes cut off.
- Fixtures may be `html`, `ts`, `js`, `mjs`, `cjs`, `jsx`, `tsx`, `vue`, `svelte`, `scss` or `css`. A ` ```file <path> ` block adds a file to the
  temporary project of the fixtures **after** it: an XLF file, a token stylesheet, a component,
  or `duxit.json` to set the rule's options. Each fixture runs in its own temporary project, as
  `fixture.<lang>`.

## Cross-file index

- SCSS: Sass rules for `@use`, `@forward` and `@import`: relative to the file, then
  `scss.loadPaths` in `duxit.json`, then `node_modules` in each folder up to the root (also
  `~pkg/...`), then tsconfig `compilerOptions.paths` from `tsconfig.base.json` (Nx) or
  `tsconfig.json`. Partials (`_x.scss`) and index files (`x/_index.scss`) count. An exact alias
  that maps to `index.ts` resolves next to that file. `sass:` modules and URLs are skipped.
- Custom properties: defined in the file, in every file it imports (directly or not), and in
  the rule's `sources`. The check reads `var()` in ordinary declarations and
  custom property values, including fallback references. In
  `--button-color: var(--unknown)`, the diagnostic points to `--unknown`.
  A definition with an interpolation (`--op-space-#{$i}`) covers every
  name with that prefix, if the prefix is longer than the rule's `prefix`: `--op-#{$name}`
  proves nothing, so the uses are still checked (and reported if no file defines them).
- Both `@import 'x'` and `@import 'x.scss'` prefer `_x.import.scss` when present.
  `@use 'x.scss'` and `@forward 'x.scss'` select the ordinary stylesheet. An exact tsconfig alias to a stylesheet (`"@theme": ["styles/tokens.scss"]`)
  loads that file.
- XLF: `<trans-unit id>` (XLIFF 1.2) and `<unit id>` (XLIFF 2). Comments and CDATA are skipped;
  `id = "x"` with spaces counts.
- Glob options (`files` of `i18n-id-exists`, `sources` of `custom-property-defined`) are
  checked when the rule loads: a bad glob is an error (exit 2), not a silent pass.
- For an Angular menu in an external template, Duxit checks TypeScript files in
  the template folder and its ancestors up to the project root. It resolves each
  literal `templateUrl` relative to the component. For example, a handler in
  `menu.ts` with `templateUrl: './views/menu.html'` counts for `views/menu.html`
  and leaves `other/menu.html` unaffected.
- Cache: `.duxit/cache/index.json` keeps each file's facts with its size and modification time.
  A changed file is read again; entries of deleted files are dropped. The folder holds its own
  `.gitignore` (`*`), so git never shows it, also in projects made before Phase 3. Delete the
  folder at any time.

## Fixes

`duxit check --fix` applies safe fixes (rules with `fix: safe`; now only `duxit/no-px`), writes
the files, checks again and reports what is left. Without `--fix`, each fixable problem shows
`fix: replace with `1.5rem` (rerun the same check with --fix)`, and JSON has a `fix` field. The px fix:

- `24px` → `1.5rem` with `base` 16; `0px` → `0rem` (a bare `0` is a number in `calc()` and
  custom properties).
- Only when the rem value is exact in at most 4 decimals (`7px` → `0.4375rem`; with base 14,
  `1px` is not fixed).
- Only where rem means the same: not in `@media` queries or the `font-size` of `html` /
  `:root` (rem is the browser's initial size there), not in Sass arithmetic (`$gap + 8px`;
  `calc(100% - 8px)` is fine) and not in Sass or unknown functions (`math.div`, `rem(4px)`).
  duxit still reports these.
- `--fix` skips a file that changed after it was checked.

## Acceptance (PLAN.md §6, Phase 3)

| Check | Result |
|---|---|
| All 10 rules pass `test-rules` | `cd tests/corpus && duxit test-rules` → "All 10 rules passed." Test: `plugins::tests::every_built_in_rule_passes_its_fixtures`, `init_creates_a_valid_project_once` |
| Counts on the owner's repo close to the known baseline (~39 SCSS files with px, ~5 templates with native checkbox/radio) | **Not run here.** The owner's repo is not in this environment and must not be (decision 27). See "Check on your repo" below. |

On the synthetic corpus (`tests/corpus`, test `corpus_flags_exactly_the_expected_files`):

| Rule | Problems |
|---|---|
| `duxit/no-px` | 31 (in 12 files; 1 more hidden by `duxit-ignore`) |
| `duxit/no-legacy-control-flow` | 9 |
| `duxit/syntax-error` | 4 (the 4 malformed files) |
| `duxit/no-join-comma` | 3 (1 in a template, 2 in TS) |
| `opticaal/no-native-checkbox` | 3 |
| `duxit/no-restricted-import` | 2 (`ts/view-model.ts`) |
| `duxit/reduced-motion` | 2 |
| `duxit/i18n-id-exists` | 1 (`@@navOrdersTitle` is not in `locale/messages.nl.xlf`) |
| `opticaal/known-op-token` | 1 (`--op-border` is defined only in an unrelated file) |

Speed (release, dev container, process start included): one file 5–6 ms with the cross-file
rules; the whole corpus (59 files) 12 ms.

## Check on your repo (Ubuntu and macOS)

**Why:** PLAN.md says Phase 3 is done when duxit finds about the same problems in your real
Opticaal repo as you know are there (~39 SCSS files with px, ~5 templates with a native
checkbox or radio). That repo must not come into this public project (decision 27), so you
run duxit on it on your own machine and send back only the counts.

**What changes in your repo:** nothing you keep. duxit only reads files. You add a few duxit
files for the test and delete them at the end. Do not commit them.

1. Build duxit from this branch (needs Rust; install it with `curl https://sh.rustup.rs -sSf | sh`
   on Ubuntu and macOS):
   ```sh
   git clone https://github.com/Turmz/duxit ~/duxit
   cd ~/duxit && git checkout phase-3/ts-scss-rules-index && cargo build --release
   ```
   (After PR #5 is merged, skip the `git checkout`.)
2. Go to the root of your Opticaal repo and add the test files:
   ```sh
   cd path/to/opticaal
   ~/duxit/target/release/duxit init
   cp ~/duxit/tests/corpus/.duxit/rules/no-native-checkbox.md ~/duxit/tests/corpus/.duxit/rules/known-op-token.md .duxit/rules/
   ```
   In `.duxit/rules/known-op-token.md`, change `sources` to where your generated token CSS is
   (for example `["packages/tokens/dist/**/*.css"]`).
3. Count the problems per rule (first line) and the files per rule (second line):
   ```sh
   ~/duxit/target/release/duxit check --cap 0 --format json | python3 -c 'import json,sys,collections as c; p=json.load(sys.stdin)["problems"]; print(c.Counter(x["rule"] for x in p)); print({r: len({x["path"] for x in p if x["rule"]==r}) for r in sorted({x["rule"] for x in p})})'
   ```
4. Send me the two printed lines. They hold only rule names and numbers, no code.
5. Remove the test files: `rm -r duxit.json .duxit`.

### First result (16 December 2026, counts only)

| Rule | Files | Known | Finding |
|---|---|---|---|
| `duxit/no-px` | 38 SCSS + 25 CSS | ~39 SCSS | Matches on SCSS. The CSS files were not in the known count. |
| `opticaal/no-native-checkbox` | 7 | ~5 | Close. The extra files are in plugins and `apps/website`. |
| `duxit/i18n-id-exists` | 196 | none | duxit bug: each id was compared with every app's XLF files. Fixed: a template now uses the XLF files of its own project (the nearest folder above it with any). |
| `opticaal/known-op-token` | 249 | none | Config: `sources` was still the corpus path, so no token was defined. |
| `duxit/syntax-error` | 7 (all `apps/website`) | none | Not Angular: the site's HTML has frontmatter and its CSS uses Tailwind. New top-level `"ignore": ["apps/website/**"]` in `duxit.json` skips it (decision 31). |

### Second result, after the fixes and config (16 December 2026)

With `sources` set to the generated token CSS and `"ignore": ["apps/website/**"]`:

| Rule | Problems | Files | Known |
|---|---|---|---|
| `duxit/no-px` | 289 | 38 SCSS + 24 CSS | ~39 SCSS: matches |
| `opticaal/no-native-checkbox` | 7 | 6 | ~5: close (the extra ones are in plugins) |
| `duxit/i18n-id-exists` | 8 | 5 | all missing in the Danish XLF of `apps/app` |
| `opticaal/known-op-token` | 7 | 4 | names that are not in the token file |
| `duxit/syntax-error` | 0 | 0 | |
| warnings (hover, reduced motion, menu keys) and `no-join-comma` | 55 | | not in the known counts |

Phase 3 acceptance is met.

## Decisions I made (please confirm or change)

1. The generic rules are a built-in plugin, `@duxit/angular`, turned on with `plugins` (not on by
   default). `duxit init` turned it on. The general ones moved to other plugins later.
2. Heuristic rules (`no-menu-role-without-keys`, `hover-needs-fallback`, `reduced-motion`) are
   warnings; the others are errors.
3. `no-px`: `allow` is empty by default, `base` is 16. px in `@media` is reported but not fixed.
4. `hover-needs-fallback`: one `@media (hover: none)` block anywhere in the file is enough.
5. `reduced-motion`: one problem per file, at the first `transition`/`animation`.
6. SCSS load paths come from `scss.loadPaths` in `duxit.json`, not from `angular.json` /
   `project.json`.

## Known gaps

- `ts.call` in templates parses each expression as TypeScript. Microsyntax keeps only the main
  expression (`*ngFor="let x of xs; trackBy: f"` → `xs`). `$localize` ids in TS are not checked
  by `i18n-id-exists`.
- `no-menu-role-without-keys` finds key handling by text (`keydown`, `keyup`, `ArrowDown`,
  `ArrowUp`) in the owning component class. Components in sibling folders are outside
  the search, and a comment containing a key name can still count as a handler.
- An import that does not resolve is skipped, so `known-op-token` may report a token that is
  defined in it. Add the folder to `scss.loadPaths`.
- XLF ids are read by a small scanner, not an XML parser (entities stay as written).
- For review-only suggestions, see [the rule API](rule-api.md#fixes).
- The SCSS indented syntax (`.sass`) is not supported.
