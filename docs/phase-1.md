# Phase 1: skeleton + one rule end to end

Status: **done; review round 1 fixed.** Date: 15 December 2026. Plan: PLAN.md §6, Phase 1.

## What is built

| Step (PLAN.md §6) | Where |
|---|---|
| 1. CLI: `duxit check [paths]`, `duxit init`, `--format text\|json`, exit codes 0/1/2 | `crates/duxit-cli` |
| 2. Load `duxit.json` and `.duxit/rules/*.md` (front matter), validate against JSON schemas | `crates/duxit-core/src/{config,rule,schema}.rs`, `crates/duxit-core/schema/` |
| 3. Pattern engine v1: template elements and attributes | `crates/duxit-core/src/pattern.rs` |
| 4. `opticaal/no-native-checkbox` end to end, inline templates included | `tests/corpus/.duxit/rules/no-native-checkbox.md`, `crates/duxit-core/src/engine.rs` |
| 5. `duxit test-rules` | `crates/duxit-core/src/testing.rs` |
| Template layer over Biome (owner's decision in `docs/spike.md`) | `crates/duxit-parsers/src/template.rs` |

## Use it (Ubuntu and macOS)

Needs Rust via rustup (`rust-toolchain.toml` picks stable). No C compiler is needed for the
duxit binary; only the spike crate uses tree-sitter.

```sh
cargo build --release -p duxit-cli      # binary: target/release/duxit
cd your-angular-repo
/path/to/duxit init                     # writes duxit.json and .duxit/rules/
/path/to/duxit check                    # whole project (.html and .ts, respects .gitignore)
/path/to/duxit check src/app/a.html     # files or folders
/path/to/duxit check --format json      # for tools, CI and the agent hook
/path/to/duxit test-rules               # run every rule's fixtures
```

Try it on the corpus: `cd tests/corpus && ../../target/release/duxit check`.

Exit codes:

| Code | `check` | `test-rules` |
|---|---|---|
| 0 | no `error` problems | every rule passes |
| 1 | at least one `error` problem | at least one rule fails |
| 2 | duxit error: no or bad `duxit.json`, bad rule file, bad path or argument, a folder that cannot be read | same (`duxit.json` is validated too) |

Phase 2 changed this: `mode`, `--phase`, the cap and the baseline now decide what blocks.
See `docs/phase-2.md`.

## Config: `duxit.json`

Schema: `crates/duxit-core/schema/config.v0.json` (`$id` `https://duxit.dev/schema/v0.json`).

```json
{
  "$schema": "https://duxit.dev/schema/v0.json",
  "mode": "advisory",
  "cap": 5,
  "rules": {
    "opticaal/no-native-checkbox": { "severity": "warning", "ignore": ["apps/legacy/**"] }
  }
}
```

- `rules.<id>.severity`: `off`, `warning` or `error` (overrides the rule file).
  With no other settings, `"<id>": "off"` is the short form.
- `rules.<id>.ignore`: extra globs, added to the rule's own `ignore`.
- Other keys in `rules.<id>` are rule options (for example `allow`), stored for Phase 3.
- `rules."duxit/syntax-error"`: `severity` (`off`, `warning`, `error`) and `ignore` for the
  built-in syntax-error problems (see below).
- `packs` is validated but not loaded yet (Phase 5); duxit prints a note.
- A `rules` key that names no loaded rule gives a note on stderr (catches typos).
- Unknown top-level keys are an error.

duxit finds the project root by walking up from the current folder to the first `duxit.json`.

## Rule files: `.duxit/rules/<name>.md`

Schema for the front matter: `crates/duxit-core/schema/rule.v0.json`.

````md
---
id: opticaal/no-native-checkbox      # required: <scope>/<name>
severity: error                      # required: error | warning
files: ["**/*.html", "**/*.ts"]      # optional; default for template rules: the same
ignore: ["packages/ui/**"]           # optional
fix: none                            # optional: none | safe | patch (Phase 3)
message: Use `ui-checkbox` ...       # optional; default "`<input>` matches `input[type=checkbox]`"
---
Prose: why the rule exists. Shown to agents as the "why" (Phase 2).

```check
template.element: input[type=checkbox], input[type=radio]
```

```fail
<input type="checkbox">
```

```pass
<ui-checkbox />
```
````

- Exactly one ` ```check ` block. Each line is `<target>: <pattern>`; `#` starts a comment.
- ` ```fail ` and ` ```pass `: at least one of each. Add `ts` after the kind
  (` ```fail ts `) to test a `.ts` file with an inline template; the default is `html`.
- Globs are relative to the project root; `*` stays inside one folder, `**` crosses folders.
- Quote globs in YAML (`"**/*.html"`): an unquoted `*` starts a YAML alias.

### Pattern syntax v1: `template.element`

For classes, IDs, attribute operators, combinators and pseudo-classes,
see the [current selector reference](patterns.md#template-elements).
These basic selectors can be combined in a comma list.

| Selector | Matches |
|---|---|
| `input` | every `<input>` (names ignore ASCII case) |
| `*` | every element |
| `input[type]` | `<input>` with a `type` attribute |
| `input[type=checkbox]`, `input[type="checkbox"]` | that value |
| `div[role=menu i]` / `div[role=menu s]` | ignore case / exact case |
| `[(click)]`, `[#ref]`, `[*ngIf]` | binding forms as attribute names |
| `input[[type]]`, `[[(ngModel)]]`, `[[attr.aria-label]=x]` | property bindings: the name in brackets (the value is the raw expression) |

Values are exact, except for the attributes that HTML lists as case-insensitive (`type`,
`dir`, `method`, ...), as CSS does for HTML. So `input[type=checkbox]` also matches
`<INPUT TYPE="Checkbox">`.

## How templates are parsed

1. `.html` files are templates. In `.ts` files, oxc finds every static `template:` string in
   `@Component({...})` (backticks without `${}`, single or double quotes). The string is
   decoded as JavaScript does (`\"`, `\'`, `\n`, `\u{...}`, line continuations), so rules see
   the template Angular sees; a map gives the `.ts` offset of every decoded byte.
2. **Block masking** (`template::mask_blocks`): block openers (`@if (...) {`, `@else if`,
   `@for`, `@switch`/`@case`/`@default`, `@defer` and its sub-blocks, `@empty`), their
   closing `}` and whole `@let ...;` declarations are replaced with spaces. Length and line
   breaks stay, so every offset is still an offset in the source. Comments, tags, attribute
   values, raw-text elements (`<textarea>`, `<script>`, `<style>`, `<title>` outside SVG),
   interpolations and ICU braces are left alone. Strings in headers and `@let` may contain
   escaped quotes (`'It\'s'`). A `@let` with no `;` is masked to the end of its line only and
   reported as a syntax error. This fixes the spike finding that Biome reads `<` in
   `@let ratio = done<total` as a tag.
3. Biome's HTML parser (Angular mode) parses the masked text. duxit turns its tree into its own
   AST (`Template { elements, blocks, errors }`); rules never see Biome node kinds.
4. Positions are byte offsets; for inline templates they go through the offset map, so
   problems point into the `.ts` file. Columns count characters.

A syntax error gives one `duxit/syntax-error` problem per template (or per `.ts` file), so a
problem in a broken file is not hidden. A file that is not valid UTF-8 gives one too, and the
other files are still checked. Default severity: warning (no effect on the exit code); set it
with `rules."duxit/syntax-error"` in `duxit.json`.

## Acceptance (PLAN.md §6, Phase 1)

| Check | Result | Proof |
|---|---|---|
| On the corpus, the rule flags exactly the expected files | `html/self-closing.html` 8:3 and 9:3, `ts/quoted-template.component.ts` 5:37 (inline template, position in the `.ts` file). No other errors. Syntax warnings only on the 3 malformed files. | `corpus_flags_exactly_the_expected_files` |
| The fixtures pass | 5 `fail` (two `ts`, one with escaped quotes; one `@let` with `\'`) and 3 `pass` fixtures | `corpus_rule_fixtures_pass` |
| Deleting the `check` block makes `test-rules` fail | exit 1, "no ```check block"; `check` exits 2 | `deleting_the_check_block_fails_test_rules` |
| One file checks in well under 100 ms | release: 2.9 ms median, 3.3 ms p95 (50 runs, process start included); whole corpus (41 files): 4.7 ms. Debug: ~8 ms. | `one_file_checks_well_under_100_ms` (fastest of 5 < 100 ms); `#[ignore]`d in the main job, run in release by the `perf` CI job |

Timing machine: 4-vCPU Intel Xeon @ 2.30 GHz cloud container (Linux), rustc 1.100.1.

Also tested: the template layer matches the oracle facts for every element and block in all 20
valid corpus templates and all 10 inline templates, with zero Biome errors
(`crates/duxit-parsers/tests/corpus.rs`); `ignore` globs, `.gitignore`, severity overrides,
`init`, escaped inline templates (position checked), non-UTF-8 files, `duxit/syntax-error`
settings, and every exit-code-2 path (`crates/duxit-cli/tests/cli.rs`). The unreadable-folder
test is skipped when run as root (root can read the folder); CI runs it as a normal user.

## Known gaps (for later phases)

- Bound values are not evaluated: `<input [type]="'checkbox'">` is not flagged by
  `input[type=checkbox]`. A selector can match the binding name (`input[[type]]`) and its raw
  expression text, but not its value.
- `mode`, `cap`, `--phase`, baseline and inline `duxit-ignore` comments: Phase 2.
- The message has no "why" or link yet: Phase 2.
- No binding-expression parser and no ICU AST yet; the block AST has openers only (no tree).
  These are the rest of the template layer (3.5–4.5 weeks in `docs/spike.md`).
- No `@angular/compiler` differential test yet (Risk 1 in `docs/spike.md`).
- Rule ids from different files must be unique; packs are not loaded (Phase 5).
