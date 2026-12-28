# Upgrading to 1.0.0

## From 0.6.0

1. Check `plugins` in `duxit.json`:
   - `duxit/no-px` moved from `@duxit/angular` (from `@duxit/standard-rules` in 1.0.0-rc.2 and
     rc.3) to its own plugin. To keep it, add `@duxit/no-px`. Its settings and baseline stay as
     they are.
   - If you do not add `@duxit/no-px`, remove the `duxit-ignore duxit/no-px` comments. A comment
     that names a rule that is not loaded is an error (`duxit/invalid-ignore`), and a baseline
     does not record it. To keep the comments, add the plugin and set `"duxit/no-px": "off"`.
   - Four general rules (`no-join-comma`, `hover-needs-fallback`, `reduced-motion` and
     `no-restricted-import`) moved from `@duxit/angular` to `@duxit/standard-rules`. With both
     plugins on, nothing changes. With only `@duxit/angular`, add `@duxit/standard-rules`, or
     these rules stop running.
2. Upgrade `@duxit/cli` and run `duxit check`. Three changes can show new findings:
   - `duxit/no-px` also checks inline styles in scripts, such as `el.style.gap = "4px"`.
   - Six rules are new: three [standard rules](rules.md#standard-rules)
     (`duxit/click-needs-button`, `duxit/icon-button-name`, `duxit/img-alt`) and three in
     [`@duxit/unslop`](unslop.md). They are warnings, so they do not block.
   - Vue, Svelte, Tailwind, PostCSS and `.d.ts` files that had a false syntax error are now
     fully checked.
3. Fix the new findings, or run `duxit baseline` to record them.

Settings, rule files, npm plugins and the baseline stay as they are. The test
`upgrade_from_0_6_0_adds_only_the_new_rules` checks this on a [project](../tests/migration/v0.6.0/) with
both plugins, a project rule, an npm plugin and a baseline. The baseline and the expected findings
were written with the published 0.6.0 binary. To go back, remove `@duxit/no-px` from `plugins`
and install 0.6.0 again: it reads a baseline that 1.0.0-rc.3 wrote.

From 0.5.1, the 0.6.0 rows in the table below apply too. From 0.5.0, the 0.5.1 rows apply as well.

## From 0.4.x

This guide covers an upgrade from Duxit 0.4.2 to the current source. The
[migration fixture](../tests/migration/v0.4.2/) is a project set up with
0.4.2: strict mode, all three kinds of rules (built-in, a project rule and
an npm plugin with a JavaScript rule) and a baseline that 0.4.2 wrote.
[`v0.4.2.json`](../tests/migration/v0.4.2.json) holds the findings 0.4.2
reported. The test `upgrade_from_0_4_2_changes_only_documented_findings`
fails if any finding in this fixture changes in a way it does not list.
The table below also has changes that the fixture does not cover.

### What stays the same

- `duxit.json`, rule files and plugins from 0.4.2 load without changes. To keep
  `duxit/no-px`, add `@duxit/no-px` to `plugins`, as the test does.
  The schema URLs stay the same.
- The baseline format is unchanged, and so are the fingerprints of all rules
  except `duxit/syntax-error`. Of the 8 problems in the 0.4.2 baseline, 7 stay
  baselined. Duxit no longer reports the other one (`opacity: 0.8` on hover).
- Exit codes keep their meaning.

### Intentional changes

| Change | Release | Effect in strict mode |
| --- | --- | --- |
| `custom-property-defined` checks `var()` in custom property values, such as `--accent: var(--app-colr)`. | 0.5.1 | **Can add blocking errors.** |
| `custom-property-defined` recognizes uppercase `VAR()`, and checks templates and scripts when the rule’s `files` include them. | 0.5.1 | **Can add blocking errors.** |
| `custom-property-defined` follows import-only files (`theme.import.scss`) for Sass `@import`. | 0.5.0 | **Can add blocking errors** for tokens defined only in the ordinary file, and can clear false ones. |
| `duxit/no-menu-role-without-keys` finds keyboard handlers in components above a nested template. | 0.5.0 | Fewer warnings. |
| Configured `sources` or `files` that match nothing give `duxit/missing-input` in place of a note. | 0.5.0 | **Can add a blocking error.** Build generated inputs before checking. |
| Tailwind class bindings such as `[class.w-1/2]`, Tailwind at-rules such as `@apply`, and a top-level `return` in a CommonJS `.js` file no longer give `duxit/syntax-error`. | 0.6.0 | Fewer warnings. Rules now check these files fully, so they can find new problems. |
| `duxit/no-join-comma` is a warning and skips `*.spec.*` and `*.test.*`. | 0.6.0 | Its findings no longer block. |
| The fingerprint of `duxit/syntax-error` uses only the source lines, not the message. | 0.6.0 | **Can add blocking errors once**, if you set this rule to `error` and baselined such errors. Run `duxit baseline` again. |
| `duxit/no-px` is in its own plugin, `@duxit/no-px`. | 1.0.0 | **Can add blocking errors.** Without the plugin the rule does not run, and each `duxit-ignore duxit/no-px` comment is an error. See [From 0.6.0](#from-060). |
| Six new rules, such as `duxit/img-alt`. | 1.0.0 | More warnings. They do not block. |
| Folder scans skip minified files, such as `app.min.js`. A hover that only dims, front matter, template code such as `{% if %}` and implied closing tags are no longer reported. | 1.0.0 | Fewer findings. Name a minified file to check it. |

See the [changelog](../CHANGELOG.md) for every change.

### Steps

1. Upgrade the `@duxit/cli` package, or the binary. To keep `duxit/no-px`, add
   `@duxit/no-px` to `plugins`.
2. Build generated inputs such as token files and translations, as CI does.
3. Run `duxit check`. Fix new errors, or run `duxit baseline` to record
   them and review the change to `.duxit/baseline.json`.
4. Run `duxit test-rules` to check that project and plugin rules still
   pass their fixtures.
5. To keep `duxit/no-join-comma` blocking, set
   `"rules": {"duxit/no-join-comma": {"severity": "error"}}`.

### Rollback

Remove `@duxit/no-px` from `plugins` and install 0.4.2 again. It reads a baseline written by the current version.
Problems that the upgrade removed, such as the false syntax errors and
`no-join-comma` findings in tests, come back and can block. Restore
`.duxit/baseline.json` from the commit before the upgrade, or run
`duxit baseline` with 0.4.2. Do not add `requires` to rule files before
you upgrade: 0.4.2 cannot load rules that use it.

Verified in December 2026 with the published 0.4.2 Linux x64 binary: a
baseline written by the current source loaded, and the check finished
with exit code 1 for the findings that came back.
