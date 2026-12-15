# Phase 0: parser spike

Status: **done; review findings fixed.** Date: 15 December 2026.

## Owner's decision (15 December 2026)

| Language | Chosen |
|---|---|
| TypeScript | **oxc_parser** |
| Angular templates | **biome_html_parser (Angular mode) + our own layer** for blocks (`@if/@for/@switch/@defer/@let`), ICU and binding expressions (estimate 3.5–4.5 weeks; see "Hybrid option" below) |
| SCSS | **biome_css_parser** (exact version pinned) |

The tables below are the spike's evidence. They were rerun after the PR #2 review (extra-facts
column, per-template counts, new fixtures). Where the spike's own recommendation differs from
the owner's decision, it is marked **superseded**.

**Input for the Phase 1 template layer.** biome_html_parser reads `<` inside a block header or
`@let` as the start of a tag: `@let ratio = done<total ? 1 : 0;` gives a parse error and an
extra element `total` (swc_html_parser does the same). So our layer must cut block headers and
`@let` out of the text *before* Biome parses it, not after. `tests/spike.rs` pins this
(`biome_html_reads_lt_in_block_headers_as_tags`).

Goal (PLAN.md §6, Phase 0): prove that Rust can parse TypeScript, Angular templates and SCSS
correctly and fast, and pick one parser per language.

## Summary

| Language | Recommended | Why, in one line | Fallback |
|---|---|---|---|
| TypeScript | **oxc_parser 0.163** | 100 % of facts, 0 extra, fastest (0.002 ms median), MIT, very active. | swc_ecma_parser |
| Angular templates | ~~tree-sitter-angular-html 1.2~~ **superseded**: owner chose biome_html_parser + own layer | Only candidate with 100 % of facts: blocks, ICU, all binding forms, inline templates. | Hand-written port of Angular's parser (5–6 weeks, see below) |
| SCSS | **biome_css_parser 0.7.3** (SCSS mode, pinned `=0.7.3`) | 100 % of facts, 0 extra, *and* full error recovery; lossless tree built for a linter. | raffia |

The main risk is the template parser. The spike's pick (tree-sitter-angular-html) is new and has
one maintainer; the owner's pick (Biome) is also new on crates.io and needs our own block, ICU
and expression layer. See [Risks and conditions](#risks-and-conditions).

## Method

### Corpus

`tests/corpus/` holds 59 synthetic files (decision 27: written for duxit, no customer code):

- 22 templates (`html/`): `@if/@else if/@else`, `@for` with `track`, `let` and `@empty`,
  `@switch`, `@defer` with `@placeholder/@loading/@error` and triggers, `@let`, `ng-container`,
  `ng-template`, `ng-content`, `*ngIf/*ngFor/*ngSwitch`, property/event/two-way/animation
  bindings, `bind-`/`on-` prefixes, `#refs`, `let-*`, pipes with arguments, `i18n` and
  `i18n-*` with `@@ids`, ICU plural/select (also nested, with elements inside), self-closing
  components, comments, SVG, non-ASCII text (æøå, emoji, flags), `&#64;`, raw text in
  `<textarea>`, `<` inside block headers and `@let` (`block-params.html`), `@if` inside an SVG
  `<title>`, and 2 malformed files.
- 19 TypeScript files (`ts/`): standalone components with inline `template:` strings (one-line,
  multi-line, non-ASCII before the template, two components in one file, single-quoted strings,
  `&#123;` escapes), `export default class`, a class in a namespace, two decorators on one line,
  semicolon-less, side-effect and double-quoted imports, `templateUrl`,
  class and member decorators, signals (`input`, `output`, `computed`, `effect`, `viewChildren`),
  generics, `const` type parameters, `satisfies`, `accessor`, `#private`, type-only imports,
  `export type *`, enums, namespaces, and 1 malformed file.
- 18 SCSS files (`scss/`): `@use` (with `as`, `as *`, `with (...)`), `@forward` (with `show`
  and `as prefix-*`), `@import` (list and `url()`), maps, `@each`, `@for`, `@while`, `@if/@else`,
  `@mixin/@include` (with `@content` and `using`), `@function/@return`, `@extend` with
  placeholders, nesting with `&`, `@media (hover: none)`, `(prefers-reduced-motion: reduce)`,
  `@media #{$query}`, `@container style()`, `@layer`, `@supports not`, `:has()/:is()/:where()`,
  `light-dark()`, `color-mix()`, `--op-*` custom properties (also interpolated names),
  `#{...}` interpolation, nested properties, `@font-face`, comments, and 1 malformed file.

### Expected facts

Each corpus file has a `<file>.facts` file next to it, for example:

```
element app-spinner 6:5
attr (keydown.enter) 4:34
attr-value type=button 7:20
block else 5:5
i18n-id cartEmpty 8:5
icu plural 2:3
tpl-element article 11:5      # inline template, position in the .ts file
use ../abstracts/mixins 1:1
var-use --op-color-primary 5:44
px 24px 30:14
media-feature prefers-reduced-motion 23:3
```

Positions are 1-based `line:col`; `col` counts characters, not bytes. The facts come from
`scripts/corpus_facts.py`, a small hand-written scanner with no parser library, so it is
independent of every candidate. I checked samples by hand (unicode columns, `@else if`, nested
ICU, inline template offsets). Where the oracle and a parser disagree, I read the source to see
which one is right; a wrong fact is fixed in the script, with a self-test case, never in the
`.facts` file. CI runs `python3 -I scripts/corpus_facts.py --self-test` (14 cases) and then
`--check`, so the facts cannot go stale.

Fact kinds were chosen to match the v0 rules (PLAN.md §5): elements and attributes
and `type=`/`role=` values (`no-native-checkbox`, `no-menu-role-without-keys`), blocks and `*ng*` attributes
(`no-legacy-control-flow`), `@@ids` (`i18n-id-exists`), `px`, signed, position at the sign (`no-px`), media features
(`hover-needs-fallback`, `reduced-motion`), `@use/@forward/@import` and `var(--op-*)`
(`known-op-token`), imports (`no-restricted-import`).

### Harness

`crates/duxit-parser-spike/src/spike/` (a separate crate, `publish = false`, so
`duxit-parsers` depends only on oxc and Biome) has one adapter per candidate. It turns the parser's tree into
facts, using only the node kinds and byte spans that the parser gives. `src/bin/spike.rs` prints
the tables below. Columns:

- **Valid files parsed**: valid files where the parser reported no syntax error.
- **Malformed: error + tree**: malformed files where the parser reported an error *and* still
  gave a tree.
- **Malformed: facts kept**: share of the malformed files' facts that the parser still found
  (error recovery).
- **Facts found**: facts in valid files with the right kind and name (raw count and %).
- **Exact line:col**: facts that also have the right position. (In every run these two columns
  are equal: no candidate found a fact at a wrong position.)
- **Extra facts**: facts the parser reported that the oracle does not have (false positives).
- **n/a**: the column has no meaning for that candidate (0 of 0, or no tree to read).
- **Median / p95 ms**: parse time per file (parse only, not fact extraction). Each file is parsed
  200 times (`--iterations 200`, the default); the file's median counts. Then median and p95 over
  all files. Release build, rustc 1.100.1, 4-vCPU Intel Xeon @ 2.30 GHz cloud container (Linux).

A candidate that panics is caught (`catch_unwind`) and counted as a panic row, not a crash.

Inline templates: the harness finds each `template:` string with oxc, passes the raw text (no
escape processing, so offsets stay exact) to the template parser, and adds the string's start
offset to every position. The `tpl-*` facts check the result in `.ts` coordinates. Each
template counts on its own: a template the harness did not extract is a failure, not a skip.

### Run it (Ubuntu and macOS)

Needs Rust (via rustup; `rust-toolchain.toml` picks stable), a C compiler for the tree-sitter
grammars, and Python 3 for the facts script.

- Ubuntu: `sudo apt install build-essential python3`
- macOS: `xcode-select --install` (gives clang; macOS has python3 with the tools)

```sh
python3 -I scripts/corpus_facts.py --self-test   # oracle self-test
python3 -I scripts/corpus_facts.py --check       # facts are up to date
cargo run --release -p duxit-parser-spike --bin spike -- --iterations 200              # tables
cargo run --release -p duxit-parser-spike --bin spike -- --iterations 200 --problems   # plus every miss and extra
cargo test --workspace --locked                  # pins the results below
```

On your own repo, locally only (decision 27; nothing is written):

```sh
cargo run --release -p duxit-parser-spike --bin spike -- --iterations 200 --corpus /path/to/your/repo
```

That folder has no `.facts` files, so only the parse-success and time columns mean something.
Inline templates are still found from the `.ts` source. A missing folder is an error (exit 2);
non-UTF-8 files are skipped with a warning.

## Results

All numbers: `cargo run --release -p duxit-parser-spike --bin spike -- --iterations 200 --problems`,
rustc 1.100.1, 4-vCPU Intel Xeon @ 2.30 GHz cloud container, 15 December 2026. Maintenance data
comes from the crates.io API on the same day.

### TypeScript (19 files, 101 facts)

| Candidate | Version | License | Maintenance | Valid files parsed | Malformed: error + tree | Malformed: facts kept | Facts found | Exact line:col | Extra facts | Median ms | p95 ms |
|---|---|---|---|---|---|---|---|---|---|---|---|
| **oxc_parser** | 0.163.0 | MIT | 61 releases in 12 months; last 14 Dec 2026; ~9.1 M downloads / 90 days | 18/18 (100 %) | 0/1 | 0/4 (0 %) | 101/101 (100 %) | 101/101 (100 %) | 0 | 0.002 | 0.004 |
| swc_ecma_parser | 48.1.1 | Apache-2.0 | 46 releases in 12 months; last 3 Dec 2026; ~10.7 M downloads / 90 days | 18/18 (100 %) | 0/1 | 0/4 (0 %) | 101/101 (100 %) | 101/101 (100 %) | 0 | 0.006 | 0.014 |

Facts per kind: import 30, import-type 7, class 25, decorator 26, template-url 3,
inline-template 10. Both parsers find every one at the right place, with no extras (also
`export default class`, a class in a namespace, two decorators on one line, semicolon-less,
side-effect and double-quoted imports, and class expressions).

**Recommendation: oxc_parser** (chosen by the owner). Same accuracy as swc, about 3× faster,
MIT, typed AST with a generated visitor (`oxc_ast_visit`), and it is the parser behind oxlint,
which is the same kind of tool as duxit. oxc 0.163 needs Rust 1.98 or newer.

### Angular templates (22 files, 420 facts)

| Candidate | Version | License | Maintenance | Valid files parsed | Malformed: error + tree | Malformed: facts kept | Facts found | Exact line:col | Extra facts | Median ms | p95 ms |
|---|---|---|---|---|---|---|---|---|---|---|---|
| tree-sitter-angular | 0.9.2 | MIT | tree-sitter org; 5 releases in 12 months; last 15 May 2026; ~2.9 k downloads / 90 days; pins tree-sitter ~0.25 (current 0.27) | 16/20 (80 %) | 2/2 | 14/17 (82 %) | 377/420 (90 %) | 377/420 (90 %) | 0 | 0.055 | 0.173 |
| tree-sitter-angular-html | 1.2.0 | MIT | one maintainer; first release 29 Oct 2026; 6 releases since; last 11 Dec 2026; ~460 downloads / 90 days | 19/20 (95 %) | 2/2 | 14/17 (82 %) | **420/420 (100 %)** | **420/420 (100 %)** | 2 | 0.042 | 0.093 |
| **biome_html_parser** (Angular mode) | 0.7.3 | MIT OR Apache-2.0 | Biome team; first crates.io release 18 Nov 2026 (1 release) | 19/20 (95 %) | 2/2 | 15/17 (88 %) | 368/420 (88 %) | 368/420 (88 %) | 3 | 0.014 | 0.023 |
| swc_html_parser (general HTML, fragment mode) | 28.0.0 | Apache-2.0 | 11 releases in 12 months; last 20 Nov 2026 | 10/20 (50 %)¹ | 1/2 | 15/17 (88 %) | 366/420 (87 %) | 366/420 (87 %) | 10 | 0.014 | 0.041 |
| markup_fmt (Angular) | 0.28.0 | MIT | 9 releases in 12 months; last 16 Nov 2026 | 20/20 (100 %) | n/a² | n/a² | n/a² | n/a² | n/a² | 0.010³ | 0.021³ |

Inline templates: 11 templates in 9 `.ts` host files (one host is the malformed `.ts` file, so
the 11th template cannot be extracted). 69 facts, positions mapped back to the `.ts` file:

| Candidate | Templates parsed | Facts found | Exact line:col in .ts | Extra facts |
|---|---|---|---|---|
| tree-sitter-angular | 10/11 | 69/69 (100 %) | 69/69 (100 %) | 0 |
| tree-sitter-angular-html | 10/11 | 69/69 (100 %) | 69/69 (100 %) | 0 |
| **biome_html_parser** | 10/11 | 62/69 (90 %) | 62/69 (90 %) | 0 |
| swc_html_parser | 9/11¹ | 62/69 (90 %) | 62/69 (90 %) | 0 |
| markup_fmt | 10/11 | n/a² | n/a² | n/a² |

Per fact kind (found of expected, + extra; valid `.html` files):

| Candidate | element (129) | attr (204) | attr-value (15) | block (44) | i18n-id (20) | icu (8) |
|---|---|---|---|---|---|---|
| tree-sitter-angular | 114 | 184 | 14 | 40 | 19 | 6 |
| tree-sitter-angular-html | 129 (+1) | 204 | 15 | 44 (+1) | 20 | 8 |
| biome_html_parser | 129 (+1) | 204 (+2) | 15 | 0 | 20 | 0 |
| swc_html_parser | 127 (+2) | 204 (+8) | 15 | 0 | 20 | 0 |

Inline per kind (expected): element 25, attr 30, attr-value 5, block 7, i18n-id 2. Both
tree-sitter grammars find all; Biome and swc find all but the 7 blocks.

1. swc_html_parser now uses the fragment parser with a `<body>` context (a `<p>Hello</p>`
   control test passes with no error). It still reports errors on 10 valid files, mostly
   `<app-x />` on a non-void element, even with `allow_self_closing`, and reads `<` in block
   headers as tags.
2. markup_fmt's parser and AST are private (`mod parser; mod ast;`), so it gives no facts and no
   error-recovery data. I used `format_text` only to see if it accepts the file.
3. markup_fmt time includes formatting, so it is not a parse-only time.

What each candidate misses:

- **tree-sitter-angular**: animation bindings (`[@fadeIn]`, `(@fadeIn.done)`, `[@.disabled]`)
  give `ERROR` nodes, and everything after them in the file is lost (2 files). Two more valid
  files have an `ERROR` node but lose no facts. It also pins `tree-sitter ~0.25`.
- **tree-sitter-angular-html**: one gap. It parses `@if (...) { ... }` *inside* `<textarea>` as a
  block (2 extra facts on line 16 of `hard-syntax.html`), where the oracle treats `<textarea>`
  content as raw text. Every other fact is right, including nested ICU, `@defer` triggers,
  `track $index`, `@let`, `<` in block headers, `&#64;` and all binding forms.
- **biome_html_parser**: elements, attributes, `type=`/`role=` values, `@@ids` and Angular
  bindings are right, but `@if/@for/...`, `@let` and ICU stay plain text (0 of 44 blocks, 0 of
  8 ICU). Its 3 extra facts and its one parse error on a valid file all come from
  `block-params.html`: `<` in `@let ratio = done<total ...` is read as a tag.
- **swc_html_parser**: same gaps as Biome, plus spec-driven errors and 10 extras.
  Representative of "general HTML parser + own Angular layer"; html5ever and similar were not
  measured separately for the same reason.

**Spike recommendation (superseded by the owner's decision): tree-sitter-angular-html**,
wrapped in our own typed template AST. It was the only candidate with every fact right.
**Owner's decision: biome_html_parser (Angular mode) + our own layer** for blocks, `@let`, ICU
and binding expressions (3.5–4.5 weeks; see the hybrid option below). Biome is the fastest
candidate (0.014 ms median) and comes from the same project as the chosen SCSS parser.

### SCSS (18 files, 95 facts)

| Candidate | Version | License | Maintenance | Valid files parsed | Malformed: error + tree | Malformed: facts kept | Facts found | Exact line:col | Extra facts | Median ms | p95 ms |
|---|---|---|---|---|---|---|---|---|---|---|---|
| raffia | 0.14.2 | MIT | one maintainer (also writes the malva formatter); 9 releases in 12 months; last 9 Dec 2026; ~94 k downloads / 90 days | 17/17 (100 %) | 0/1 | 0/4 (0 %) | 95/95 (100 %) | 95/95 (100 %) | 0 | 0.009 | 0.016 |
| **biome_css_parser** (SCSS) | 0.7.3 | MIT OR Apache-2.0 | Biome team, very active repo; but crates.io releases are rare (1 in 12 months, 18 Nov 2026); ~2.4 k downloads / 90 days | 17/17 (100 %) | 1/1 | **4/4 (100 %)** | 95/95 (100 %) | 95/95 (100 %) | 0 | 0.023 | 0.043 |
| tree-sitter-scss-modern | 0.4.0 | MIT | one maintainer (same as tree-sitter-angular-html); first release 4 Oct 2026; 7 releases since | 17/17 (100 %) | 1/1 | 2/4 (50 %) | 95/95 (100 %) | 95/95 (100 %) | 0 | 0.037 | 0.064 |

Facts per kind: `@use` 14, `@forward` 3, `@import` 2, `@include` 5, `@mixin` 4, `@function` 3,
custom property definitions 9, `var(--…)` uses 20, `px` values 30 (signed), media features 5
(`@media` only, also boolean `(hover)`). All three find all of them at the right place, with no
extras, also interpolated names like `--op-#{string.unquote($name)}`. Feature names inside
`@supports` and `@container style()` are not counted as media features or property definitions.

The difference is error recovery and the shape of the tree:

- **raffia** has a typed AST with spans and is the fastest. It has `recoverable_errors()` for
  some error kinds, but on the malformed sample it returns no tree at all. While an agent is
  half-way through an edit, duxit could then report only "syntax error" for such a file.
- **biome_css_parser** gives a lossless tree (rowan CST plus typed node wrappers in
  `biome_css_syntax`) with dedicated SCSS nodes (`SCSS_USE_AT_RULE`, `SCSS_MODULE_CONFIGURATION`,
  `SCSS_INCLUDE_AT_RULE`, `SCSS_INTERPOLATION`, `SCSS_NESTING_DECLARATION`, …). It kept every
  fact in the malformed file. It is the parser that Biome's own CSS linter uses.
- **tree-sitter-scss-modern** is correct but young, generic (string node kinds) and kept only
  half the facts in the malformed file.

**Recommendation: biome_css_parser** (chosen by the owner). Pinned `=0.7.3` (with
`biome_css_syntax`) and upgraded on purpose, because its API is 0.x and crates.io releases are
rare.

### Rejected without measuring

| Candidate | Reason |
|---|---|
| grass / grass_compiler 0.13.4 | Last release 4 Aug 2024. A compiler: no public AST for linting. |
| sasso, rust-scss, undercoat, fugo-sass, accent-sass | Compilers (SCSS → CSS), not linting ASTs. |
| lightningcss | MPL-2.0 and no SCSS syntax. |
| tree-sitter-scss 1.0.0 | Last release April 2024; tree-sitter-scss-modern covers newer syntax. |
| oak-scss 0.0.11 | 0.0.x; pulls in tokio, LSP and MCP crates. |
| rangular-parser | "Angular-subset" parser for a Leptos framework, not Angular's grammar. |
| tree-sitter-angular-codemod | Fork; last release March 2025. |
| html5ever, tl, other HTML parsers | Same class as swc_html_parser (measured): no Angular syntax. |

Maintenance data comes from the crates.io API (release dates, download counts). The GitHub API
is not reachable from this session, so I could not read stars, open issues or commit activity.

## Risks and conditions

1. **Template parser.** The owner chose biome_html_parser + our own layer. Conditions:
   - Rules use only our own template AST, never Biome node kinds.
   - Our layer takes block headers, `@let` and ICU out of the text *before* Biome parses it
     (Biome reads `<` there as a tag; see the finding at the top).
   - Phase 1 adds a differential test: run Angular's own compiler (`@angular/compiler`
     `parseTemplate`, dev-only Node script, not in the duxit binary) on the corpus and compare
     element, block and binding spans with ours.
   - biome_html_parser is pinned `=0.7.3` and upgraded on purpose (0.x API, one crates.io
     release so far).
2. **Two tree models** (oxc typed AST, Biome CST). The pattern engine in
   Phase 1 must sit on our own small facts layer per language, not on the raw trees.
3. **TypeScript error recovery.** On the malformed `.ts` file, oxc and swc both stop and give no
   AST. For v0 that is fine: duxit reports the syntax error and skips TS rules for that file
   (ESLint does the same). Inline templates in that file are skipped too.
4. **C toolchain.** Only the spike crate needs it (tree-sitter grammars). `duxit-parsers` and the
   duxit binary are pure Rust after the crate split.
5. **Columns are characters.** LSP (v1) needs UTF-16 columns. Easy to add from byte offsets.
6. **The corpus is small and synthetic.** Run `--corpus` on your real repo locally before
   Phase 3 (decision 27).
7. **Build pins.** `rust-version = "1.98"` (oxc 0.163 needs it), CI runs clippy and tests with
   `--locked`, and every Biome crate is pinned `=0.7.3`.

## Effort estimate: hand-written Angular template parser (fallback)

(The chosen path is the hybrid option at the end of this section.)

Basis: Angular's own parser on `main` (`22.4.0-next.1`, read 15 December 2026), lines of
TypeScript:

| Part | Angular files | Lines |
|---|---|---|
| HTML + blocks + ICU lexer/parser | `ml_parser/lexer.ts` 1,703, `parser.ts` 859, `ast.ts` 263, `tokens.ts` 269, `tags.ts` + `html_tags.ts` 262 | ~3,350 (+ 2,146 lines of entity table, data only) |
| Expression parser | `expression_parser/lexer.ts` 806, `parser.ts` 1,996, `ast.ts` 948 | ~3,750 |
| Block parameters (`@for` track/let, `@defer` triggers) | `render3/r3_control_flow.ts` 744, `r3_deferred_blocks.ts` 333, `r3_deferred_triggers.ts` 774 | ~1,850 |
| **Total** | | **~9,000** |

Grammar scope: HTML tokenizer with Angular's rules (raw-text elements, entities, self-closing
components, implicit end tags, namespaces), interpolation, ICU (nested), all blocks and their
parameters, attribute forms (`[x]`, `(x)`, `[(x)]`, `*x` microsyntax, `#ref`, `let-x`, `bind-`,
`on-`, `bindon-`, `@anim`, `i18n-*`), and the expression grammar (pipes, safe navigation,
non-null, template literals, `typeof`, assignments in events).

Estimate for one person, with the corpus and harness from this spike:

| Work | Weeks |
|---|---|
| HTML + blocks + ICU lexer and parser, with spans | 2 |
| Expression parser | 1.5 |
| Microsyntax and block parameters | 1 |
| Error recovery, differential test against `@angular/compiler`, fuzzing | 1–1.5 |
| **Total** | **5.5–6** (~7–10 k lines of Rust) |

Plus upkeep for each Angular major release (two per year).

**Hybrid option, chosen by the owner** (Biome HTML + our own block/ICU layer): Biome already gets elements, attributes
and bindings right. We would add a block and ICU parser over its text nodes (~2–3 weeks) and an
expression parser (~1.5 weeks). Cheaper than a full parser, but biome_html_parser is also new on
crates.io and its Angular mode is young. Total 3.5–4.5 weeks. The layer must also pre-split
block headers and `@let` (see the finding at the top).

## Known gaps in this spike

- No `@angular/compiler` comparison yet (the oracle is our own scanner; see Risks 1).
- Inline templates with `${...}` substitutions are not handled (Angular needs a static string).
  Single- and double-quoted `template:` strings are handled.
- On the malformed `.scss` file raffia returns no tree, even though it has `recoverable_errors()`
  for some error kinds. That claim is limited to this one sample.
- The biome_html pin test leaves out `block-params.html`, where Biome gives 3 extra facts (the
  `<` finding above); a separate test pins that gap.
- Only parse time is measured, not memory or binary size.
- Timing is from one cloud container; absolute numbers on your desktop and laptop will differ,
  but the ranking should hold.
