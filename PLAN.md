# duxit — handover plan

> **duxit** (Latin *dux*, "guide" + *it*, "the code"). A fast, standalone code checker for
> TypeScript, Angular templates and SCSS, built in Rust, designed to work **with** AI agents
> instead of against them. Home: `github.com/Turmz/duxit`. Planned domain: `duxit.dev`.
> License: MIT (already in the repo).

This file is for the agent that builds duxit. It holds every decision made with the owner
(Turmz), the reason behind each one, and a step-by-step build plan. Read it all before you
write code. If something here conflicts with what the owner says later, the owner wins.

---

## 1. Why duxit exists

The owner runs an Angular monorepo (LionChart / Opticaal) with ~100 written rules and
learnings for agents. Mapping those rules to ESLint, Stylelint, Playwright and agent hooks
showed these gaps:

1. **Each tool sees one language.** ESLint sees TS, Stylelint sees SCSS, and Angular
   templates fall between them (the owner's repo even converts templates to JSX to lint them).
2. **Nothing checks across files.** A template uses an `@@id` missing from `messages.da.xlf`.
   SCSS uses a `--op-*` token that does not exist. No linter sees this.
3. **Agent hooks and CI drift apart.** The best checks ran only in Claude's push hook, so
   human PRs skipped them.
4. **Rules and checks are not linked.** A rule lives in prose and its check lives in a
   config, so they drift and an agent can't see *why* a check fired.
5. **Linters talk to people, not agents.** They show no "why", have no cap on output and
   block at every step.

duxit's goal is **one tool, one config and one rule format** for TS + templates + SCSS + the
links between them, with output and timing made for agents.

Out of scope for now: runtime/browser behaviour (Playwright stays separate) and formatting
(Prettier/@stylistic stay separate).

---

## 2. Decision log (all questions asked and the owner's answers)

| # | Question | Decision | Why |
|---|---|---|---|
| 1 | New engine, or a layer over ESLint/Stylelint? | **Separate, standalone Rust engine** with its own parsers and rules. It runs *next to* ESLint/Stylelint, not through them. An ESLint bridge comes later or never. | Rust was chosen for speed (see 6). Spawning Node linters costs ~1 s, so it can't be "instant". Running alongside allows adoption without migration (the oxlint/Biome path). |
| 2a | Check a file instantly after an edit? | **Yes.** Target is well under 1 s per file; ms for pattern rules. | Core promise to agents. |
| 2b | Block at every step? | **No.** While the agent works, duxit *advises*. It *blocks* only at "done" (Stop hook), pre-push and CI. | The agent must not feel stopped at every turn. |
| 2c | Message content | **Each problem says what is wrong, why (the rule's prose, with a link) and the fix or a patch.** | Agents fix things right when they know why. |
| 2d | Old violations | **`mode: "advisory"` (default after install) → everything is a warning. `duxit baseline` records current violations. `mode: "strict"` → new violations block, baselined ones stay warnings.** | Owner asked for a strict switch. A baseline stops "strict" from blocking the whole legacy codebase at once. |
| 2e | Output flooding | **Cap: configurable, default 5 problems per check, then "and N more".** Most severe first. | Keeps the agent's context small. |
| 3 | Same result in editor, hook and CI? | **Yes, non-negotiable.** One engine, one config, every entry point. | Fixes the "hook-only check" gap. |
| 4 | Where rules come from | **Option B: prose + check + fixtures in the same file.** No LLM judges in the blocking path. duxit is fully standalone. An optional `openPurpose` setting in `duxit.json` to read rules from OpenPurpose is **later**, not v0. | Deterministic, reviewable, and readable by agents. |
| 5 | "Learning becomes a check" loop | **Yes, this is the wedge.** When a person corrects an agent, the agent proposes a duxit rule with pass/fail fixtures. | Turns one-off corrections into lasting checks. |
| 6 | Language and first framework | **Rust. Angular first** (owner's stack), even though React/JSX has more reach. | Speed; and the owner can dogfood it on a real Angular monorepo. |
| 7 | Rule protection | **Agents may not edit rule files directly. They propose instead** (see 13). The hook blocks direct edits to `.duxit/rules/**` and `duxit.json`. Inline disables need a reason and appear in reports. | Otherwise an agent could delete the rule that blocks it. |
| 8 | Complex rules beyond patterns | **Three levels:** (1) declarative patterns in the rule file (most rules); (2) JS/TS rule functions run in a **JS engine embedded in the Rust binary** (e.g. QuickJS via `rquickjs`), no Node needed; (3) built-in Rust rules from the core team for hot paths. No "JS→Rust compiler" exists for general JS. | Frontend devs write JS; only the rules that need JS pay its cost. |
| 9 | How agents/editors get results | **v0: fast CLI (`duxit check <files>`) + a Claude Code hook calling it. v1: LSP** (editor squiggles and quick fixes). **Later: MCP server** so agents can *pull* ("which rules apply to this file?", "explain rule X"). | CLI is the base for all others. |
| 10 | License | **MIT** (same as ESLint, Stylelint, Prettier). | Already in repo. |
| 11 | First rules | **About 10 rules that prove TS, templates, SCSS *and* cross-file checks** (list in §5). Generic rules need **exceptions**. Opticaal-specific rules go in a **separate plugin**. | No native checkbox and `--op-*` tokens only apply to Opticaal. |
| 11a | Exception mechanisms | **All three:** rule options in `duxit.json` (e.g. `allow: ["1px"]`), per-rule path ignores, inline comment with a required reason (`/* duxit-ignore duxit/no-px: hairline border */`). | Owner's pick. |
| 12 | Config format | **`duxit.json`** (JSON; no TS config). | Fast to load, no JS engine at startup, familiar. Owner does not know TOML. |
| 13 | Sharing rules | **Rule plugins via npm**, e.g. `@duxit/angular`, `@opticaal/duxit-rules`. | Installs like ESLint configs. |
| 14 | Audience | **Public repo `Turmz/duxit`, but v0 is for the owner first.** Polish comes after dogfooding. | Owner wants it public; v0 doesn't need to be polished. |
| 15 | Autofix | **Safe fixes only** (cannot change behaviour, e.g. px→rem). Riskier fixes are shown as a patch for the agent or person to apply. | |
| 16 | Install | **npm** (`npm i -D @duxit/cli`; npm refused the unscoped name `duxit` as too similar to other packages) with **prebuilt Rust binaries per OS**, like Biome. The owner uses **Ubuntu (desktop) and macOS (laptop)**, so ship linux-x64, linux-arm64, darwin-x64 and darwin-arm64 first. Windows later. | Frontend devs already have npm; plugins come from npm too. |
| 17 | Angular syntax | **Modern + legacy:** `@if/@for/@switch/@defer/@let`, `ng-container`, `ng-template`, *and* `*ngIf/*ngFor/*ngSwitch`. Also bindings, events, i18n attributes and ICU. | A rule must be able to ban legacy syntax. |
| 18 | Template locations | **Both external `.html` and inline `template:` strings** in components, with correct line/column mapping back to the `.ts` file. | Inline templates are common. |
| 19 | First build step | **Parser spike before any rules** (see §6, Phase 0). | Rust parser maturity, above all for Angular templates and SCSS, is the biggest risk. |
| 20 | Output format | **Readable text by default; `--format json` for tools, CI and the hook.** | |
| 21 | How proposals work | **Proposal file:** `duxit propose` writes `.duxit/proposals/<id>.md` (prose, check, fixtures). A person runs `duxit accept <id>` to move it into `.duxit/rules/`. | Keeps a person in control of the rules. |
| 22 | Where project rules live | **`.duxit/rules/*.md`**, one Markdown file per rule, next to `duxit.json`. | Prose-first, easy to review. |
| 23 | CI | **Plain CLI step:** `npx duxit check`. Works in any CI. A GitHub Action wrapper comes later. | |
| 24 | SCSS imports | **Yes, resolve `@use` / `@forward` / `@import` in v0** so token and variable checks are correct across files. | This is the cross-file value. |
| 25 | Rule ids | **`duxit/<name>` for core rules, `<scope>/<name>` for plugin rules** (e.g. `opticaal/no-native-checkbox`). | No name clashes between plugins; like ESLint plugins. |
| 26 | Inline exception syntax | **`/* duxit-ignore <rule-id>: <reason> */`** (and `// duxit-ignore ...` / `<!-- duxit-ignore ... -->`). The reason is required. | Owner's pick; familiar word. |
| 27 | Parser corpus | **Synthetic only** in the repo. The agent writes realistic Angular/TS/SCSS samples. Checks against the owner's real repo run locally only and are never committed. | No customer code in a public repo. |
| 28 | Versioning | **Semver from `0.1.0`.** Rule-format version in the `$schema` URL (`duxit.dev/schema/v0.json`). | 0.x while the design still changes. |
| 29 | Name availability | **`duxit` was free on npm and `duxit.dev` was free (owner checked, 15 December 2026).** The owner registers the domain and reserves the npm name. | Grab both before the repo gets attention. |
| 30 | Name of rule packages | **`plugins`, not `packs`** (owner, 16 December 2026): `"plugins": ["@duxit/angular"]` in `duxit.json`. Loading a plugin also turns its rules on, as in oxlint. | ESLint and Stylelint users know the word. |
| 31 | Skipping whole folders | **Top-level `ignore` in `duxit.json`** (owner, 16 December 2026): globs of files that no rule checks, like ESLint `ignores`. Per-rule `ignore` still adds to it. | A monorepo can hold non-Angular code (for example a static site). |

---

## 3. Concepts

- **Rule:** one Markdown file. Front matter holds the metadata, the body holds the prose
  (shown to agents as the "why"), and fenced blocks hold the check and its tests.
- **Check block** (` ```check `): runs on the real code. It is a declarative pattern, or a
  reference to a JS rule function / built-in rule.
- **Fixtures** (` ```fail ` / ` ```pass `): test the *rule itself*, like ESLint's
  RuleTester. `duxit test-rules` fails if a `fail` sample is not flagged or a `pass` sample is.
  Every rule needs at least one of each.
- **Plugin:** an npm package with rule files (and optional JS rule functions).
- **Baseline:** `.duxit/baseline.json`, keyed by rule id + file + a stable fingerprint
  (not line numbers), so unrelated edits don't invalidate it.
- **Mode:** `advisory` or `strict` (see decision 2d).
- **Phase of a run:** `edit` (advise only), `done` / `push` / `ci` (block in strict mode).

### Example rule file (shape to refine in Phase 1)

````md
---
id: opticaal/no-native-checkbox
severity: error
files: "**/*.html"
ignore: ["packages/ui/**"]
fix: none
---
Use `ui-checkbox` (or `ui-radio-list`, `ui-switch`), never a native checkbox or radio,
so styling and accessibility stay consistent across the app.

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

### Example `duxit.json` (shape to refine)

```json
{
  "$schema": "https://duxit.dev/schema/v0.json",
  "mode": "advisory",
  "cap": 5,
  "plugins": ["@duxit/angular", "@opticaal/duxit-rules"],
  "rules": {
    "duxit/no-px": { "allow": ["1px"], "ignore": ["packages/legacy/**"] }
  }
}
```

---

## 4. Architecture (v0)

```
duxit (Rust, one binary)
├── config      duxit.json + plugins + .duxit/rules + baseline
├── discovery   files, ignores, Nx/monorepo-aware paths
├── parsers     TS (oxc candidate) · Angular templates (spike decides) · SCSS (spike decides)
├── index       cross-file facts: SCSS @use graph, defined tokens/classes, xlf ids, template↔component
├── rules       pattern engine · embedded JS engine (rquickjs candidate) · built-in Rust rules
├── fixes       safe autofix + patch output
├── report      text / JSON, cap, severity order, advisory vs strict, baseline filter
└── cli         check · test-rules · baseline · propose · accept · init · explain
```

- **Speed:** parse each file once and share the AST across all rules. The cross-file index is
  cached on disk (`.duxit/cache/`) and updated per changed file, so `duxit check <one file>`
  stays fast in a big monorepo.
- **Determinism:** same input gives the same output, with no network and no LLM in the check
  path.
- Crate names above are **candidates to verify in Phase 0**, not decisions.

---

## 5. The v0 rule set (~10 rules)

These come from the owner's real repo. They cover every parser and the cross-file index.

**Core / `@duxit/angular` (generic):**
1. `no-px`: no `px` in SCSS. Options: `allow` (e.g. `1px`), ignores. Safe fix px→rem where
   the base is known.
2. `no-legacy-control-flow`: no `*ngIf` / `*ngFor` / `*ngSwitch` (use `@if/@for/@switch`).
3. `no-join-comma`: no `.join(", ")` in templates/TS for user-facing lists; use
   `Intl.ListFormat`.
4. `i18n-id-exists`: every `@@id` in a template exists in every configured XLF file
   (cross-file).
5. `no-menu-role-without-keys`: `role="menu|menuitem"` or `aria-haspopup="menu"` requires
   arrow-key handling.
6. `hover-needs-fallback`: a control revealed by `:hover` also needs a `@media (hover: none)`
   path.
7. `reduced-motion`: a file with `transition`/`animation` must handle
   `prefers-reduced-motion`.
8. `no-restricted-import` (configurable): e.g. ban `@angular/animations` or `@angular/router`
   in view models.

**`@opticaal/duxit-rules` (project plugin, dogfood only):**

9. `opticaal/no-native-checkbox` (outside `packages/ui`).
10. `opticaal/known-op-token`: every `--op-*` used in SCSS is defined in the generated token
    CSS (cross-file, needs SCSS import resolution).

---

## 6. Build plan, step by step

After v0, new projects also enable `@duxit/standard-rules` (see [the rule list](docs/rules.md)).
Project-specific policies remain in separate plugins.

Each phase ends with its acceptance check. Don't start a phase before the previous one's
check passes. Work on a branch, open small PRs into `master`, and keep `master` green.

### Phase 0: parser spike (1–2 days)
Goal: prove Rust can parse real code correctly and fast.
1. Set up a Cargo workspace (`crates/duxit-cli`, `crates/duxit-core`, `crates/duxit-parsers`),
   with `cargo fmt`, `clippy` and a GitHub Actions CI on Ubuntu + macOS.
2. Build a **synthetic** corpus (decision 27): ~50 realistic `.ts`, `.html` and `.scss`
   files written for duxit, never copied from customer code, covering: `@if/@for/@switch/@defer/@let`,
   `*ngIf`, `ng-container`, ICU messages, `i18n-*` attributes, inline templates in `.ts`,
   SCSS `@use/@forward/@each`, maps, `light-dark()`.
3. Try candidate parsers:
   - TS: `oxc_parser`.
   - Angular templates: check what exists (e.g. a tree-sitter Angular grammar, any Rust port of
     Angular's template parser). If nothing is good enough, plan a hand-written parser and
     estimate it.
   - SCSS: check Rust SCSS parsers (e.g. `raffia`, `grass`) for a full-fidelity AST with
     positions.
4. Measure parse success rate, position accuracy and time per file.
5. **Acceptance:** a short `docs/spike.md` with the parser choice per language, the numbers,
   and gaps. **Show it to the owner before Phase 1.**

### Phase 1: skeleton + one rule end to end (3–5 days)
1. CLI: `duxit check [files]`, `duxit init`, `--format text|json`, exit codes
   (0 = clean, 1 = blocking problems, 2 = duxit error).
2. Load `duxit.json`, `.duxit/rules/*.md` and front matter, and validate against a JSON
   schema.
3. Pattern engine v1 for template elements/attributes.
4. Rule `opticaal/no-native-checkbox` end to end, including inline templates.
5. `duxit test-rules`: run every rule's `fail`/`pass` fixtures.
6. **Acceptance:** on the corpus, the rule flags exactly the expected files; the fixtures pass;
   deleting the `check` block makes `test-rules` fail; one file checks in well under 100 ms.

### Phase 2: report, modes, baseline, exceptions (3–4 days)
1. Message format: rule id, location, short "what", the rule prose as "why", fix/patch.
2. Cap (config, default 5) with "and N more", sorted by severity.
3. `mode: advisory|strict`; `--phase edit|done|push|ci`.
4. `duxit baseline` + fingerprinting.
5. Exceptions: rule options, path ignores, inline `duxit-ignore <rule>: <reason>` (no reason
   means it is itself a problem).
6. **Acceptance:** tests for each mode × phase combination; a baselined problem stays a warning
   in strict mode; a new one blocks; an inline allow with no reason is reported.

### Phase 3: TS + SCSS rules and the cross-file index (1–2 weeks)
1. TS patterns (imports, calls such as `.join(", ")`).
2. SCSS parser integration with `@use/@forward/@import` resolution (incl. `node_modules`
   and tsconfig/Nx paths).
3. Index: defined tokens, XLF ids, template↔component links; on-disk cache.
4. Implement the rest of the §5 rules, each with fixtures.
5. Safe autofix (px→rem) + `--fix`.
6. **Acceptance:** all 10 rules pass `test-rules`; on the owner's repo the counts are close to
   the known baseline (e.g. ~39 SCSS files with px, ~5 templates with native checkbox/radio);
   explain any difference.

### Phase 4: agent integration (2–3 days)
1. Claude Code hook config, shipped as `duxit init --agent claude`:
   - After each edit: `duxit check <edited file> --phase edit` (advise; never blocks).
   - Stop/"done" and pre-push: `duxit check --changed --phase done` (blocks in strict mode).
   - Block direct agent edits to `.duxit/rules/**`, `duxit.json` and `.duxit/baseline.json`.
2. `duxit propose` (writes `.duxit/proposals/<id>.md` and runs its fixtures) and
   `duxit accept <id>` (person only; moves it into rules).
3. `duxit explain <rule>` prints the prose.
4. **Acceptance:** in a demo repo an agent edits a file, gets advice within the hook, can't
   finish while a strict problem remains, and can propose (not apply) a rule change.

### Phase 5: JS rules + plugins + npm release (1 week)
1. Embedded JS engine for rule functions, with a small stable API (AST visit, report, fix).
2. Plugin loading from `node_modules` (`plugins` in `duxit.json`).
3. npm distribution: `duxit` package + per-OS binary packages (linux-x64/arm64,
   darwin-x64/arm64).
4. Move rules 9–10 into a real `@opticaal/duxit-rules` plugin (private, for dogfooding).
5. **Acceptance:** `npm i -D @duxit/cli` works on Ubuntu and macOS; one JS rule runs with no Node
   process; CI in the owner's repo runs `npx duxit check`.

### Later (not v0)
LSP server (started: `duxit lsp` and a VS Code extension with quick fixes and `source.fixAll.duxit`, see `docs/lsp.md`) · MCP server (started: `duxit init --mcp` for setup and `duxit mcp` with optional rule proposals, see `docs/mcp.md`) · GitHub Action with PR annotations (started: `action.yml`, see `docs/github-action.md`) · `openPurpose` setting in
`duxit.json` · Windows binaries (started: win32-x64 and win32-arm64, see `docs/windows.md`) · optional ESLint bridge · duxit.dev docs
site (started: `docs/index.html` on GitHub Pages).

### Native coding agent integrations

Keep the existing Claude Code hooks and shared MCP server. Build one adapter
per PR, in this order. Check the current client documentation and event
payloads before implementing each adapter.

1. **OpenAI Codex** (implemented, see [setup and limits](docs/codex.md)) — `duxit init --agent codex` and `duxit hook codex`.
   Use project hooks for patch feedback, protected paths, push and stop
   checks. Document trust, local npm binaries and supported client versions.
2. **Gemini CLI** (implemented, see [setup and limits](docs/gemini.md)) — `duxit init --agent gemini` and `duxit hook gemini`.
   Map native `BeforeTool`, `AfterTool` and `AfterAgent` events to the same project policy.
3. **Cursor** (implemented, see [setup and limits](docs/cursor.md)) — `duxit init --agent cursor` and `duxit hook cursor`.
   Verify editor and background agent behavior in live Cursor sessions separately.
4. **GitHub Copilot** (implemented, see [setup and limits](docs/copilot.md)) — `duxit init --agent copilot`.
   Verify CLI, VS Code and cloud agent sessions separately.
5. **Antigravity CLI** (experimental, see [setup and limits](docs/antigravity.md)) — `duxit init --agent antigravity`.
   Verify advice and continuation behavior in a live agy session.
6. **Windsurf Cascade** (implemented, see [setup and limits](docs/windsurf.md)) — `duxit init --agent windsurf`.
   Verify denied actions and user-visible advice in a live desktop session.
7. **Cline** (implemented, see [setup and limits](docs/cline.md)) — `duxit init --agent cline`.
   Verify pre-tool cancellation and post-edit context in a live workspace.
8. **OpenCode** (implemented, see [setup and limits](docs/opencode.md)) — `duxit init --agent opencode`.
   Verified edit advice and protected writes with OpenCode 1.19.6 and a local mock model.
   Check the idle warning separately in a live TUI.

For each client, preserve existing project settings on repeated setup, leave
global configuration and trust decisions to the user, and keep checks local.
Give actionable feedback after edits. Apply the existing strict-mode policy
where the host supports blocking. Document coverage gaps and keep CI as the
final enforcement point. Test clean and failing edits, a blocked push, stop
retry behavior, malformed settings and coexistence with another agent.
Use synthetic projects and verify setup on Ubuntu and macOS.

### Later: more languages and frameworks
Today duxit checks `.html`, `.ts`, `.js`, `.mjs`, `.cjs`, `.jsx`, `.tsx`, `.vue`, `.svelte`, `.scss` and `.css` (`EXTENSIONS` in `engine.rs`). Plain HTML
and CSS already work, because Angular templates are HTML. In this order, one PR each:

1. **Vanilla JS** (implemented): Oxc parses `.js`, `.mjs` and `.cjs` for `ts.call` and
   `ts.import` rules, including static CommonJS `require()` calls.
2. **React (JSX/TSX)** (implemented): Oxc maps JSX opening tags and props to template
   facts for `template.element` rules. Synthetic examples live in `tests/react` and
   expected facts in the parser and CLI tests.
3. **Vue** (implemented): Biome's Vue parser identifies component blocks and directives,
   Oxc checks scripts and Biome checks CSS and SCSS. See `tests/vue` and the parser
   and CLI tests for expected facts and source locations.
4. **Svelte** (implemented): Biome parses markup and block expressions, including
   `{#if}`, `{#each}` and `{#await}`. Vue and Svelte share script and style handling.
   See `tests/svelte` and the parser and CLI tests.

Each one first gets a synthetic corpus and expected facts, like Phase 0 (decision 27), and
its parser choice is checked against current versions and licenses, not memory.

---

## 7. Risks to watch

- **Angular template parser** is the biggest unknown. If no Rust parser is good enough,
  a hand-written one is a large but bounded job, since the template grammar is smaller than TS.
- **SCSS resolution** (load paths, `node_modules`, Nx aliases) has many edge cases.
- **Scope creep:** v0 does not replace ESLint. Only add rules that serve agents or need
  cross-file knowledge.
- **Speed vs JS rules:** profile; keep hot rules in Rust.

---

## 8. Open questions for the owner (ask with selectable options)

None. Questions 25–29 in §2 were answered on 15 December 2026.

---

## 9. How to work with the owner

- The owner uses **Ubuntu (desktop) and macOS (laptop)**. All setup guides must cover both.
- Plan first, then do the work, then check it for errors.
- Answer in short Simplified Technical English. Use 🟢 (verified, and name what you ran),
  🟡 (should work, untested) or 🔴 (guessed or stuck). Use 🤖 for your next steps and 👤
  for anything the owner must do.
- Ask questions as **selectable options**, not open text.
