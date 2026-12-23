# Upgrading from 0.4.x

This guide covers an upgrade from Duxit 0.4.2 to the current source. The
[migration fixture](../tests/migration/v0.4.2/) is a project set up with
0.4.2: strict mode, all three kinds of rules (built-in, a project rule and
an npm plugin with a JavaScript rule) and a baseline that 0.4.2 wrote.
[`v0.4.2.json`](../tests/migration/v0.4.2.json) holds the findings 0.4.2
reported. The test `upgrade_from_0_4_2_changes_only_documented_findings`
fails if any finding changes that is not listed below.

## What stays the same

- `duxit.json`, rule files and plugins from 0.4.2 load without changes.
  The schema URLs stay the same.
- The baseline format and fingerprints are unchanged. All 8 problems in
  the 0.4.2 baseline stay baselined.
- Exit codes keep their meaning.

## Intentional changes

| Change | Release | Effect in strict mode |
| --- | --- | --- |
| `custom-property-defined` checks `var()` in custom property values, such as `--accent: var(--app-colr)`. | 0.5.1 | **Can add blocking errors.** |
| Configured `sources` or `files` that match nothing give `duxit/missing-input` in place of a note. | 0.5.0 | **Can add a blocking error.** Build generated inputs before checking. |
| Tailwind class bindings such as `[class.w-1/2]`, Tailwind at-rules such as `@apply`, and a top-level `return` in a CommonJS `.js` file no longer give `duxit/syntax-error`. | Next release | Fewer warnings. Rules now check these files fully, so they can find new problems. |
| `duxit/no-join-comma` is a warning and skips `*.spec.*` and `*.test.*`. | Next release | Its findings no longer block. |

See the [changelog](../CHANGELOG.md) for every change.

## Steps

1. Upgrade the `@duxit/cli` package, or the binary.
2. Build generated inputs such as token files and translations, as CI does.
3. Run `duxit check`. Fix new errors, or run `duxit baseline` to record
   them and review the change to `.duxit/baseline.json`.
4. Run `duxit test-rules` to check that project and plugin rules still
   pass their fixtures.
5. To keep `duxit/no-join-comma` blocking, set
   `"rules": {"duxit/no-join-comma": {"severity": "error"}}`.

## Rollback

Install 0.4.2 again. It reads a baseline written by the current version.
Problems that the upgrade removed, such as the false syntax errors and
`no-join-comma` findings in tests, come back and can block. Restore
`.duxit/baseline.json` from the commit before the upgrade, or run
`duxit baseline` with 0.4.2. Do not add `requires` to rule files before
you upgrade: 0.4.2 cannot load rules that use it.

Verified in December 2026 with the published 0.4.2 Linux x64 binary: a
baseline written by the current source loaded, and the check finished
with exit code 1 for the findings that came back.
