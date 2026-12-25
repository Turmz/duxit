# Phase 2: report, modes, baseline, exceptions

Status: **done, waiting for review.** Date: 15 December 2026. Plan: PLAN.md §6, Phase 2
(decisions 2b, 2c, 2d, 2e, 7, 11a, 26).

## What is built

| Step (PLAN.md §6) | Where |
|---|---|
| 1. Message: rule id, location, short "what", rule prose as "why" with a link | `crates/duxit-core/src/report.rs`, `builtin.rs` |
| 2. Cap (`cap` in duxit.json, default 5; `--cap`) with "and N more", most severe first | `report.rs`, `engine.rs` (sort) |
| 3. `mode: advisory\|strict`, `--phase edit\|done\|push\|ci` | `policy.rs` |
| 4. `duxit baseline` and fingerprints | `baseline.rs`, `duxit-cli` |
| 5. Exceptions: rule options, path ignores, inline `duxit-ignore <rule>: <reason>` | `engine.rs` (options), `directives.rs`, `builtin.rs` |

## Report

```text
html/self-closing.html:8:3  error  opticaal/no-native-checkbox
  Use `ui-checkbox`, `ui-radio-list` or `ui-switch`, not a native checkbox or radio.
  why: Use `ui-checkbox` (or `ui-radio-list`, `ui-switch`), never a native checkbox or radio, so styling and accessibility stay consistent across the app.
  see: .duxit/rules/no-native-checkbox.md
html/self-closing.html:9:3  error  opticaal/no-native-checkbox
  Use `ui-checkbox`, `ui-radio-list` or `ui-switch`, not a native checkbox or radio.
ts/quoted-template.component.ts:5:37  error  opticaal/no-native-checkbox
  Use `ui-checkbox`, `ui-radio-list` or `ui-switch`, not a native checkbox or radio.
3 problems (3 errors, 0 warnings) in 2 files. Mode strict, phase ci: 3 blocking.
```

- Line 1: location, effective severity (`warning (baseline)` for baselined problems), rule id.
  The path is relative to the folder you run duxit in, so `path:line:col` opens at the line
  when you click it in the VS Code or Cursor terminal (Ctrl-click on Ubuntu, Cmd-click on
  macOS). In other terminals that support OSC 8 links (GNOME Terminal, iTerm2, kitty,
  WezTerm), the path is also a hidden `file://` link that opens the file, usually not at the
  line. Links are off when the output is not a terminal, with `NO_COLOR`, in the VS Code
  terminal, and on Windows. The "for a person to review" list uses the same paths. JSON output and the agent hooks keep paths relative to the project root.
- Line 2: the "what": the rule's `message`, or the matched pattern.
- `why`: the first paragraph of the rule prose, once per rule per run, then `see:` the rule
  file (built-in rules link to `docs/rules.md`).
- Order: blocking problems first, then other errors, then warnings; then path and position.
- Cap: at most `cap` problems (duxit.json, default 5; `--cap N`; `0` = all), then
  `...and N more (showing 5 of 7; use --cap 0 to see all)`.
- Problems hidden by `duxit-ignore` are listed with their reason (decision 7).
- Fix or patch: rules declare `fix: none|safe|patch`; real fixes come in Phase 3.

`--format json` gives the same data: `problems` (capped; each with `rule`, `severity`,
`ruleSeverity`, `blocking`, `baselined`, location, `message`, `fingerprint`), `suppressed`
(capped the same way; each with `reason`),
`rules` (full prose as `why`, `link`, `fix` for each rule used), and `summary` (`files`,
`problems`, `shown`, `omitted`, `errors`, `warnings`, `blocking`, `baselined`, `suppressed`,
`notFullyChecked`: files with a `duxit/syntax-error`), plus `mode` and `phase`. `severity` is after mode and baseline (always `warning` in advisory
mode); `ruleSeverity` is the rule's own severity, so tools can still tell errors apart.

## Modes and phases

| mode | phase | new problem, `error` rule | baselined problem | `warning` rule |
|---|---|---|---|---|
| advisory (default) | any | warning | warning | warning |
| strict | `edit` | error, **does not block** | warning | warning |
| strict | `done`, `push`, `ci` | **error, blocks (exit 1)** | warning | warning |

- `--phase` default: `ci`, so a plain `npx duxit check` in CI blocks in strict mode
  (decision 23). The agent hook will pass `--phase edit` after each edit and `--phase done` at
  "done" (Phase 4).
- Exit codes: 0 = nothing blocks, 1 = at least one blocking problem, 2 = duxit error.
- Change from Phase 1: in advisory mode nothing blocks, so `duxit init` + `duxit check`
  never exits 1 until you choose `strict`.

## Baseline

```sh
duxit baseline        # writes .duxit/baseline.json from every current problem
```

On a copy of the corpus: `Recorded 6 problems in 6 entries in .duxit/baseline.json (41 files).`
Then `duxit check` gives `6 problems (0 errors, 6 warnings, 6 baselined) ... phase ci.` and
exit 0. One entry:

```json
{
  "version": 1,
  "problems": [
    {
      "rule": "opticaal/no-native-checkbox",
      "path": "html/self-closing.html",
      "fingerprint": "a44ba397710d877d",
      "count": 1,
      "message": "Use `ui-checkbox`, `ui-radio-list` or `ui-switch`, not a native checkbox or radio."
    }
  ]
}
```

- Key: rule id + file + fingerprint. The fingerprint is a stable 64-bit FNV-1a hash of the rule
  id and the problem's source text with whitespace collapsed (for templates: the opening tag).
  No line numbers, so edits elsewhere in the file keep the problem baselined; re-indenting or
  re-wrapping the tag does too. For `duxit/syntax-error` the text is the source lines
  it points at, so the same diagnostic on another line is a new problem. The diagnostic's
  wording is not part of it.
- Identical problems in one file share a key; `count` says how many are known. One more
  identical problem is new and blocks. Problems are matched in source order, so if the new one
  is added above the known ones, the report marks the last one as new: the count is right, the
  line may not be.
- `duxit/invalid-ignore` is never recorded or matched: fix the comment instead.
- `duxit baseline` records rule severities (no mode, no old baseline) and skips problems hidden
  by `duxit-ignore`. Run it again to drop fixed problems.
- A broken baseline file is a duxit error for `duxit check` (exit 2); `duxit baseline` does not
  read it, so it can rebuild it.

## Exceptions

1. **Rule options.** A rule declares options with defaults in its front matter; a project sets
   them in `duxit.json`. Unknown options and wrong JSON types are errors (exit 2), also for a
   rule with `"severity": "off"` (or `"off"` for short).

   ```yaml
   options:
     allow: []
   ```

   ```json
   { "rules": { "duxit/no-px": { "allow": ["1px"] } } }
   ```

   No Phase 1–2 rule reads options yet; `duxit/no-px` (Phase 3) is the first.
2. **Path ignores.** `ignore` in the rule front matter, plus `rules.<id>.ignore` in
   `duxit.json` (from Phase 1).
3. **Inline.** `duxit-ignore <rule-id>[, <rule-id>]: <reason>` in `<!-- -->`, `/* */`,
   `/** */` or `//`.
   - On its own line, it applies to the next line with code. Blank lines and other comments
     (one-line or multi-line, `duxit-ignore` or not) in between are skipped, so several can
     stack and an explaining comment can sit between.
   - After code on a line, it applies to that line.
   - Several comments on one line are skipped too. Code right after the directive on its
     own line is its target.
   - It works in `.html` files and in inline templates in `.ts` files. In `.html` files only
     `<!-- -->` is a comment. Other file types (`.md`, `.scss`) are not scanned, also when
     named on the command line.
   - The keyword must be followed by a space or `:`; `duxit-ignore,` is not a directive.
   - No reason, no rule id, or an unknown rule id gives `duxit/invalid-ignore` (error). With no
     reason, the comment does not apply. See `docs/rules.md`. Comments are checked in every
     checked `.html` and `.ts` file, also where no rule applies.
   - Comments are found by text, not parsed: `// duxit-ignore` inside a TypeScript string
     counts as a directive.

## Acceptance (PLAN.md §6, Phase 2)

| Check | Proof |
|---|---|
| Tests for each mode × phase combination | `policy::tests::every_mode_and_phase` (unit, all 4 phases × 2 modes × new/baselined/warning); `every_mode_and_phase_combination` (CLI, end to end) |
| A baselined problem stays a warning in strict mode | `every_mode_and_phase_combination`, `baseline_survives_unrelated_edits_and_counts_duplicates` |
| A new problem blocks | same two tests (exit 1 in `done`, `push`, `ci`; exit 0 in `edit`) |
| An inline allow with no reason is reported | `inline_ignore_needs_a_reason` (also: the comment does not apply; an unknown id is reported; suppressed problems appear with their reason) |

Also tested: cap and order (`cap_shows_the_most_severe_first`), options
(`rule_options_are_declared_and_typed`, `options_of_disabled_rules_are_checked`), broken
baseline (`bad_baseline_is_an_error`, `broken_baseline_can_be_rebuilt`), review fixes
(`invalid_ignore_is_never_baselined`, `directives_are_checked_in_files_no_rule_applies_to`,
`ignore_with_no_rule_id_before_the_colon_is_reported`,
`stacked_and_commented_ignores_reach_the_code`, `syntax_error_fingerprint_follows_the_source`,
`builtin_rule_ids_are_reserved`, `json_keeps_the_rule_severity_and_caps_suppressed`),
directive parsing (`directives::tests`), and the pinned fingerprint hash
(`baseline::tests`). The corpus project now uses `"mode": "strict"`.

## Decisions I made (please confirm or change)

- Default `--phase` is `ci` (see above).
- An inline `duxit-ignore` on its own line applies to the next line with code.
- `duxit/invalid-ignore` has severity `error` and cannot itself be ignored or baselined.
- Project rules cannot use a built-in rule id (`duxit/syntax-error`, `duxit/invalid-ignore`).
- `--cap` and the cap also apply to `--format json` (it is meant for agents), with full
  counts in `summary`.

## Known gaps

- No report of baseline entries that no longer match (fixed problems); rerun `duxit baseline`.
- No report of `duxit-ignore` comments that hide nothing.
- No patches or `--fix` yet (Phase 3).
- `duxit baseline` always records the whole project.
