# Compatibility policy

From 1.0.0, Duxit follows [semantic versioning](https://semver.org/).
**A minor or patch upgrade must not silently change what blocks a merge.**
This page lists what that covers and how changes are made.

Before 1.0.0, a minor release (0.x) can break any of the following. The
[changelog](../CHANGELOG.md) lists each break and how to migrate. See
[upgrading from 0.4.x](migration.md).

## What is stable

| Surface | Stable | Not stable |
| --- | --- | --- |
| Command line | Command names, documented flags and their values, and exit codes: 0 when nothing blocks, 1 when a problem blocks, 2 when Duxit cannot complete the check. | `text` and `pretty` output, which are for people. Help text. |
| JSON report | `--format json` fields keep their name, type and meaning. New fields can appear: ignore fields you do not know. | Order of fields, whitespace, and the wording of `message` and `why`. |
| GitHub annotations | `--format github` keeps one annotation per problem, with its file, range, level and rule ID as the title. | Annotation text. |
| Rules | Built-in rule IDs, default severity, files, options and fix kind (`none`, `safe` or `patch`), except for the [minor release changes](#what-can-change-in-a-minor-release) below. | Messages and prose. |
| `duxit.json` | Every documented field and its meaning, and the [config schema](https://duxit.dev/schema/v0.json) URL. | |
| Rule files | The Markdown format, front matter fields, check patterns and fixtures, and the [rule schema](https://duxit.dev/schema/rule.v0.json) URL. | |
| Baselines | The `.duxit/baseline.json` format (`version: 1`) and how fingerprints are computed. A baseline written by 1.0.0 keeps working in every 1.x release. | Where a `duxit/syntax-error` points: a parser update can report the error on another line. |
| JavaScript rules | The [JavaScript rule API](rule-api.md) and the npm plugin format. | Which file a fact covers when the parser improves. |
| Editors and agents | LSP behavior defined by the protocol, MCP tool names and parameters, and `duxit init --agent` client names. | MCP result text, and client behavior that Duxit does not control. |

## What can change in a minor release

- **New rules** in `@duxit/standard-rules`, `@duxit/angular` and `@duxit/no-px` start as
  warnings. A later major release can make one an error.
- **Lower severity or narrower scope** for a built-in rule. Neither can
  add a blocking problem.
- **New fields** in `duxit.json`, rule front matter, the JSON report and
  the JavaScript rule API.
- **Bug fixes that find more problems.** A parser fix can check a file
  that Duxit skipped, or a rule fix can find a missed case. The changelog
  lists these under “May find new problems”. In strict mode, such problems
  block until you fix them or run `duxit baseline`.

## What needs a major release

- Removing or renaming a command, flag, JSON field, config field, front
  matter field or built-in rule.
- Changing an exit code or the meaning of a field.
- Raising a built-in rule’s default severity, or widening its default
  `files`.
- Changing the fingerprint so that existing baselines no longer match.

## Deprecation

To remove or rename something:

1. In a minor release, keep the old form working and add the replacement.
   Duxit warns on standard error when a project uses the old form. JSON
   output stays valid.
2. List the old form, its replacement and the migration step in the
   changelog.
3. Remove the old form in the next major release, not before.

To change a default in a way that can add blocking problems:

1. In a minor release, add a setting that turns on the new behavior, and
   announce the coming change in the changelog.
2. Change the default in the next major release. The old behavior stays
   available as a setting where practical.

Schema URLs never stop working. A new schema version gets a new URL.

## Experimental features

Experimental features can change or be removed in any release. Their
guides say “experimental”. `duxit check`, `baseline` and `explain`
print a note on standard error when `duxit.json` enables
`@duxit/unslop`. `duxit init --agent antigravity` and `duxit import` print
the same kind of note. JSON output stays valid.

| Feature | Why |
| --- | --- |
| [Antigravity CLI hooks](antigravity.md) | Tested only with synthetic events. |
| [`duxit import`](openpurpose.md) | Tested with a synthetic export, not with the export of a running OpenPurpose server. |
| [`@duxit/eslint-plugin`](eslint.md) | New, and not on npm yet. It has its own version number. |
| [`@duxit/unslop`](unslop.md) | Visual heuristics that are still tuned from real projects. Its rule IDs are stable, but severities, defaults and options can change. |

A feature leaves this list in a minor release after it has been verified.
The changelog says when.
