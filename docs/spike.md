# Phase 0: parser spike

Status: **done.** Date: 15 December 2026.

## Owner's decision (15 December 2026)

| Language | Chosen |
|---|---|
| TypeScript | **oxc_parser** |
| Angular templates | **biome_html_parser (Angular mode) + our own layer** for blocks (`@if/@for/@switch/@defer/@let`), ICU and binding expressions (estimate 3.5–4.5 weeks; see "Hybrid option" below) |
| SCSS | **biome_css_parser** (exact version pinned) |

The tables and recommendations below are the spike's evidence, kept as they were.

Goal (PLAN.md §6, Phase 0): prove that Rust can parse TypeScript, Angular templates and SCSS
correctly and fast, and pick one parser per language.

## Summary

| Language | Recommended | Why, in one line | Fallback |
|---|---|---|---|
| TypeScript | **oxc_parser 0.163** | 100 % of facts, fastest (0.003 ms median), MIT, very active. | swc_ecma_parser |
| Angular templates | **tree-sitter-angular-html 1.2** (behind our own template AST) | Only candidate with 100 % of facts: blocks, ICU, all binding forms, inline templates. | Hand-written port of Angular's parser (5–6 weeks, see below) |
| SCSS | **biome_css_parser 0.7** (SCSS mode) | 100 % of facts *and* full error recovery; lossless tree built for a linter. | raffia |

The main risk is the template parser: the best one is new (first release 29 October 2026) and
has one maintainer. See [Risks and conditions](#risks-and-conditions).

## Method

### Corpus

`tests/corpus/` holds 56 synthetic files (decision 27: written for duxit, no customer code):

- 21 templates (`html/`): `@if/@else if/@else`, `@for` with `track`, `let` and `@empty`,
  `@switch`, `@defer` with `@placeholder/@loading/@error` and triggers, `@let`, `ng-container`,
  `ng-template`, `ng-content`, `*ngIf/*ngFor/*ngSwitch`, property/event/two-way/animation
  bindings, `bind-`/`on-` prefixes, `#refs`, `let-*`, pipes with arguments, `i18n` and
  `i18n-*` with `@@ids`, ICU plural/select (also nested, with elements inside), self-closing
  components, comments, SVG, non-ASCII text (æøå, emoji, flags), `&#64;`, raw text in
  `<textarea>`, and 2 malformed files.
- 17 TypeScript files (`ts/`): standalone components with inline `template:` strings (one-line,
  multi-line, non-ASCII before the template, two components in one file), `templateUrl`,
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
which one is right. CI runs `python3 -I scripts/corpus_facts.py --check`, so the facts cannot go
stale.

Fact kinds were chosen to match the v0 rules (PLAN.md §5): elements and attributes
(`no-native-checkbox`, `no-menu-role-without-keys`), blocks and `*ng*` attributes
(`no-legacy-control-flow`), `@@ids` (`i18n-id-exists`), `px` (`no-px`), media features
(`hover-needs-fallback`, `reduced-motion`), `@use/@forward/@import` and `var(--op-*)`
(`known-op-token`), imports (`no-restricted-import`).

### Harness

`crates/duxit-parsers/src/spike/` has one adapter per candidate. It turns the parser's tree into
facts, using only the node kinds and byte spans that the parser gives. `src/bin/spike.rs` prints
the tables below. Columns:

- **Valid files parsed**: valid files where the parser reported no syntax error.
- **Malformed: error + tree**: malformed files where the parser reported an error *and* still
  gave a tree.
- **Malformed: facts kept**: share of the malformed files' facts that the parser still found
  (error recovery).
- **Facts found**: share of facts in valid files with the right kind and name.
- **Exact line:col**: share of facts that also have the right position. (In every run these two
  columns are equal: no candidate found a fact at a wrong position.)
- **Median / p95 ms**: parse time per file (parse only, not fact extraction). Each file is parsed
  200 times; the file's median counts. Then median and p95 over all files. Release build,
  4-vCPU Intel Xeon 2.3 GHz cloud container.

Inline templates: the harness finds each `template:` string with oxc, passes the raw text (no
escape processing, so offsets stay exact) to the template parser, and adds the string's start
offset to every position. The `tpl-*` facts check the result in `.ts` coordinates.

### Run it (Ubuntu and macOS)

Needs Rust (via rustup; `rust-toolchain.toml` picks stable), a C compiler for the tree-sitter
grammars, and Python 3 for the facts script.

- Ubuntu: `sudo apt install build-essential python3`
- macOS: `xcode-select --install` (gives clang; macOS has python3 with the tools)

```sh
cargo run --release -p duxit-parsers --bin spike                # tables
cargo run --release -p duxit-parsers --bin spike -- --problems  # plus every miss
cargo test --workspace                                          # pins the results below
```

On your own repo, locally only (decision 27; nothing is written):

```sh
cargo run --release -p duxit-parsers --bin spike -- --corpus /path/to/your/repo
```

That folder has no `.facts` files, so only the parse-success and time columns mean something.

## Results

### TypeScript (17 files)

| Candidate | Version | License | Maintenance | Valid files parsed | Malformed: error + tree | Malformed: facts kept | Facts found | Exact line:col | Median ms | p95 ms |
|---|---|---|---|---|---|---|---|---|---|---|
| **oxc_parser** | 0.163.0 | MIT | 61 releases in 12 months; last 14 Dec 2026; ~9.1 M downloads / 90 days | 16/16 (100 %) | 0/1 | 0 % | 100 % | 100 % | 0.003 | 0.006 |
| swc_ecma_parser | 48.1.1 | Apache-2.0 | 46 releases in 12 months; last 3 Dec 2026; ~10.7 M downloads / 90 days | 16/16 (100 %) | 0/1 | 0 % | 100 % | 100 % | 0.009 | 0.026 |

Facts: 82 (imports, type-only imports, classes, class and member decorators, `templateUrl`,
inline-template start). Both parsers find all of them at the right place.

**Recommendation: oxc_parser.** Same accuracy as swc, about 3× faster, MIT, typed AST with a
generated visitor (`oxc_ast_visit`), and it is the parser behind oxlint, which is the same kind of
tool as duxit. Note: oxc 0.163 needs Rust 1.98 or newer (we use stable, now 1.100).

### Angular templates (21 files)

| Candidate | Version | License | Maintenance | Valid files parsed | Malformed: error + tree | Malformed: facts kept | Facts found | Exact line:col | Median ms | p95 ms |
|---|---|---|---|---|---|---|---|---|---|---|
| tree-sitter-angular | 0.9.2 | MIT | tree-sitter org; 5 releases in 12 months; last 15 May 2026; ~2.9 k downloads / 90 days; pins tree-sitter ~0.25 (current 0.27) | 16/19 (84 %) | 2/2 | 93 % | 89 % | 89 % | 0.077 | 0.336 |
| **tree-sitter-angular-html** | 1.2.0 | MIT | one maintainer; first release 29 Oct 2026; 6 releases since; last 11 Dec 2026; ~460 downloads / 90 days | 18/19 (95 %) | 2/2 | 80 % | **100 %** | **100 %** | 0.061 | 0.165 |
| biome_html_parser (Angular mode) | 0.7.3 | MIT OR Apache-2.0 | Biome team; first crates.io release 18 Nov 2026 (1 release) | 19/19 (100 %) | 2/2 | 87 % | 89 % | 89 % | 0.024 | 0.043 |
| swc_html_parser (general HTML) | 28.0.0 | Apache-2.0 | 11 releases in 12 months; last 20 Nov 2026 | 0/19 (0 %)¹ | 2/2 | 87 % | 89 % | 89 % | 0.020 | 0.090 |
| markup_fmt (Angular) | 0.28.0 | MIT | 9 releases in 12 months; last 16 Nov 2026 | 19/19 (100 %) | 2/2 | n/a² | n/a² | n/a² | 0.016³ | 0.029³ |

Inline templates in `.ts` files (7 files, 57 facts), positions mapped back to the `.ts` file:

| Candidate | Templates parsed | Facts found | Exact line:col in .ts |
|---|---|---|---|
| tree-sitter-angular | 7/7 | 100 % | 100 % |
| **tree-sitter-angular-html** | 7/7 | **100 %** | **100 %** |
| biome_html_parser | 7/7 | 88 % | 88 % |
| swc_html_parser | 0/7¹ | 88 % | 88 % |
| markup_fmt | 7/7 | n/a² | n/a² |

Per fact kind (found of expected, valid `.html` files):

| Candidate | element (122) | attr (199) | block (38) | i18n-id (19) | icu (6) |
|---|---|---|---|---|---|
| tree-sitter-angular | 107 | 179 | 34 | 18 | 4 |
| tree-sitter-angular-html | 122 | 199 | 38 | 19 | 6 |
| biome_html_parser | 122 | 199 | 0 | 19 | 0 |
| swc_html_parser | 122 | 199 | 0 | 19 | 0 |

1. swc_html_parser follows the HTML spec, so it reports errors on every Angular template (no
   doctype, unclosed elements; with default settings also `<app-x />` on a non-void element).
   It still builds a tree.
2. markup_fmt's parser and AST are private (`mod parser; mod ast;`), so it gives no facts. I used
   `format_text` only to see if it accepts the file.
3. markup_fmt time includes formatting, so it is not a parse-only time.

What each candidate misses:

- **tree-sitter-angular**: animation bindings (`[@fadeIn]`, `(@fadeIn.done)`, `[@.disabled]`)
  give `ERROR` nodes, and everything after them in the file is lost (2 files). One more valid
  file has an `ERROR` node but loses no facts. It also pins `tree-sitter ~0.25`.
- **tree-sitter-angular-html**: one gap. It parses `@if (...) { ... }` *inside* `<textarea>` as a
  block, where the oracle treats `<textarea>` content as raw text. I expect Angular to treat it as
  text too, but this must be checked against Angular's own compiler in Phase 1. Every other fact
  is right, including nested ICU with elements inside, `@defer` triggers, `track $index`, `@let`,
  `&#64;` and all binding forms. It also parses binding *expressions* (calls, pipes, members),
  which `no-join-comma` needs in templates.
- **biome_html_parser**: elements, attributes and Angular bindings are right, but `@if/@for/...`,
  `@let` and ICU stay plain text. Adding them is our own work (see the hybrid option below).
- **swc_html_parser**: same as Biome (no blocks, no ICU, no bindings as such), plus spec-driven
  tree changes and errors. Representative of "general HTML parser + own Angular layer";
  html5ever and similar were not measured separately for the same reason.

**Recommendation: tree-sitter-angular-html**, wrapped in our own typed template AST in
`duxit-parsers` (rules never see tree-sitter node names), so we can swap the backend later
without changing rules. Reasons: it is the only candidate that gets every fact right, including
inline-template mapping; it recovers from errors (tree-sitter always gives a tree); it is fast
enough (0.06 ms median, 0.17 ms p95 per file, far below the "well under 1 s" target); MIT; the
grammar sources and generated C parser are in the crate, so we can vendor or fork it if the
maintainer stops.

### SCSS (18 files)

| Candidate | Version | License | Maintenance | Valid files parsed | Malformed: error + tree | Malformed: facts kept | Facts found | Exact line:col | Median ms | p95 ms |
|---|---|---|---|---|---|---|---|---|---|---|
| raffia | 0.14.2 | MIT | one maintainer (also writes the malva formatter); 9 releases in 12 months; last 9 Dec 2026; ~94 k downloads / 90 days | 17/17 (100 %) | 0/1 | 0 % | 100 % | 100 % | 0.010 | 0.023 |
| **biome_css_parser** (SCSS) | 0.7.3 | MIT OR Apache-2.0 | Biome team, very active repo; but crates.io releases are rare (1 in 12 months, 18 Nov 2026); ~2.4 k downloads / 90 days | 17/17 (100 %) | 1/1 | **100 %** | 100 % | 100 % | 0.039 | 0.082 |
| tree-sitter-scss-modern | 0.4.0 | MIT | one maintainer (same as tree-sitter-angular-html); first release 4 Oct 2026; 7 releases since | 17/17 (100 %) | 1/1 | 50 % | 100 % | 100 % | 0.058 | 0.096 |

Facts: 90 (`@use` 14, `@forward` 3, `@import` 2, `@include` 5, `@mixin` 4, `@function` 3,
custom property definitions 9, `var(--…)` uses 19, `px` values 27, media features 4). All three
find all of them at the right place, also interpolated names like `--op-#{string.unquote($name)}`.

The difference is error recovery and the shape of the tree:

- **raffia** has a typed AST with spans and is the fastest, but it stops at the first syntax
  error and gives no tree. While an agent is half-way through an edit, duxit could then report
  only "syntax error" for the whole file.
- **biome_css_parser** gives a lossless tree (rowan CST plus typed node wrappers in
  `biome_css_syntax`) with dedicated SCSS nodes (`SCSS_USE_AT_RULE`, `SCSS_MODULE_CONFIGURATION`,
  `SCSS_INCLUDE_AT_RULE`, `SCSS_INTERPOLATION`, `SCSS_NESTING_DECLARATION`, …). It kept every
  fact in the malformed file. It is the parser that Biome's own CSS linter uses.
- **tree-sitter-scss-modern** is correct but young, generic (string node kinds) and kept only
  half the facts in the malformed file.

**Recommendation: biome_css_parser.** Pin an exact version and upgrade on purpose, because its
API is 0.x and crates.io releases are rare.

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

1. **Template parser bus factor.** tree-sitter-angular-html has one maintainer and is 7 weeks
   old. Conditions for using it:
   - Rules use only our own template AST, never tree-sitter node kinds.
   - Phase 1 adds a differential test: run Angular's own compiler (`@angular/compiler`
     `parseTemplate`, dev-only Node script, not in the duxit binary) on the corpus and compare
     element, block and binding spans with ours.
   - If the grammar stops being maintained, we vendor it (MIT, the C sources are in the crate)
     or switch to the hand-written parser below.
2. **Three tree models** (oxc typed AST, tree-sitter CST, Biome CST). The pattern engine in
   Phase 1 must sit on our own small facts layer per language, not on the raw trees.
3. **TypeScript error recovery.** On the malformed `.ts` file, oxc and swc both stop and give no
   AST. For v0 that is fine: duxit reports the syntax error and skips TS rules for that file
   (ESLint does the same). Inline templates in that file are skipped too.
4. **C toolchain at build time.** tree-sitter grammars compile C. Fine on Ubuntu
   (`build-essential`) and macOS (Xcode command line tools), and npm users get prebuilt
   binaries (decision 16).
5. **Columns are characters.** LSP (v1) needs UTF-16 columns. Easy to add from byte offsets.
6. **The corpus is small and synthetic.** Run `--corpus` on your real repo locally before
   Phase 3 (decision 27).

## Effort estimate: hand-written Angular template parser (fallback)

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

**Hybrid option** (Biome HTML + our own block/ICU layer): Biome already gets elements, attributes
and bindings right. We would add a block and ICU parser over its text nodes (~2–3 weeks) and an
expression parser (~1.5 weeks). Cheaper than a full parser, but biome_html_parser is also new on
crates.io and its Angular mode is young.

## Known gaps in this spike

- No `@angular/compiler` comparison yet (the oracle is our own scanner; see Risks 1).
- Inline templates with `${...}` substitutions are not handled (Angular needs a static string).
- Only parse time is measured, not memory or binary size.
- Timing is from one cloud container; absolute numbers on your desktop and laptop will differ,
  but the ranking should hold.
