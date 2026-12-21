# Duxit roadmap to 1.0.0

A team should be able to adopt Duxit on an existing frontend, teach it a
project rule, and trust the result from the first edit through CI. **1.0.0
means teams can upgrade without silently changing what blocks a merge.**

**Next PR — publish the two JSON schemas.** A new `duxit.json` points editors
to a URL that returns 404. The CLI already validates files using the embedded
schemas. Serving those same files fixes editor discovery without changing
validation.

The milestones below are proposed priorities. Each checkbox describes a
result we can verify. The order can change as we learn from real projects.

**Release check in parallel.** Confirm the [npm launcher](https://www.npmjs.com/package/@duxit/cli)
and all six platform packages are available for the latest tag. Follow the
[release guide](docs/release.md) to check publishing credentials and plan
the move to npm Trusted Publishing before the current token expires.

## Where we are

The [0.4.0 source](https://github.com/Turmz/duxit/tree/v0.4.0) includes the
following capabilities. See the [changelog](CHANGELOG.md) for release history.

| Area | Implemented |
| --- | --- |
| Frontend checks | JavaScript, TypeScript, HTML, CSS, SCSS, Angular, JSX/TSX, Vue and Svelte. The [cross-file index](docs/phase-3.md) connects components, translations and style tokens. |
| Rules | [Markdown rules with fixtures](docs/rules.md), embedded [JavaScript checks and npm plugins](docs/phase-5.md), built-in standard and Angular rules, and optional [Unslop](docs/unslop.md) checks. |
| Adoption | Advisory and strict modes, baselines, scoped exceptions with reasons, safe fixes, terminal reports, JSON and [GitHub annotations](docs/github-action.md). |
| Editors and agents | [LSP and VS Code](docs/lsp.md), [MCP](docs/mcp.md), rule proposals with human acceptance and nine [native integrations](README.md#where-it-runs). Client capabilities vary. |
| Distribution | One Rust CLI and an npm launcher with six platform packages for Linux, macOS and [Windows](docs/windows.md) on x64 and arm64. |

## Milestone 1 — Make checks reproducible

A developer should be able to explain why an editor, a push hook and CI
agree or differ. Tackle each source of disagreement in a separate PR.

- [ ] **Serve the schemas.** In the [Pages workflow](.github/workflows/pages.yml),
  copy the [config schema](crates/duxit-core/schema/config.v0.json) to
  `/schema/v0.json` and the [rule schema](crates/duxit-core/schema/rule.v0.json)
  to `/schema/rule.v0.json` in the site artifact. Check each published path
  against its `$id`. Verify both live URLs return the corresponding JSON and
  an editor can resolve the schema in a freshly initialized project.
- [ ] **Check the commit being pushed.** The [push hook](crates/duxit-cli/src/agent.rs)
  reads committed file contents, but the [engine](crates/duxit-core/src/engine.rs)
  still reads cross-file facts from disk. Start with a failing test where an
  uncommitted translation hides a missing ID in the commit. Cover the reverse
  case, SCSS imports and deleted files. Compare results with a clean checkout
  of the same commit, including warmed caches. Leave the working tree intact.
- [ ] **Cover policy inputs too.** Test an unstaged change to the config,
  baseline, ignores or project rules while pushing. Document how installed
  plugins are resolved. Report unavailable inputs instead of silently
  combining two revisions.
- [ ] **Exercise the upgrade path.** On a synthetic project with existing
  violations, record a baseline, introduce one new error and run the CLI,
  an agent hook and CI. The old finding stays a warning, the edit gets
  advice and the new error blocks in strict CI. Repeat on a real project
  locally and record aggregate results only. Confirm the private Opticaal
  plugin and CI setup separately from the [synthetic example](docs/phase-5.md).

## Milestone 2 — Show fixes people can review

Keep automatic fixes safe. Give people and agents a way to inspect a proposed
change when applying it automatically could alter behavior.

- [ ] **Define a review-only suggestion.** Start with one rule and a
  fixture showing the original source, proposed diff and expected result.
  Specify the file, source range and replacement in JSON. Show a readable
  preview in the terminal. Running `--fix` must leave the suggested edit
  untouched, even alongside a safe fix in the same file.
- [ ] **Carry the distinction into clients.** Test inline templates, Unicode,
  CRLF, overlapping edits and stale source. Editor fix-all must skip
  suggestions. MCP and agent responses must distinguish a proposal from
  a change already applied.
- [ ] **Improve rule quality from real findings.** Triage false positives
  in standard and Angular rules before adding more defaults. Start with
  unresolved SCSS imports and keyboard handling across component files.
  Each change needs a failing example and a nearby valid counterexample.
  Record any change to default severity or scope in the changelog.
- [ ] **Set the JavaScript rule API boundary.** Document supported facts,
  locations, reporting, fixes and execution limits. Use a real rule to
  evaluate missing SCSS or template-expression facts. Run existing plugin
  fixtures unchanged before expanding the API.

## Milestone 3 — Prove the integrations

- [ ] **Record client evidence.** For each row below, capture the client
  version, OS, steps and result in the linked guide. Distinguish replayed
  events from a live session. Test a clean edit, a violation, a protected
  write and a strict push where supported. Verify setup twice with an
  existing hook and another agent installed.
- [ ] **Verify MCP with real clients.** In two clients, compare a saved
  file and an unsaved draft with the CLI. Check that the default server
  cannot propose rules and that opt-in proposals still require human approval.
- [ ] **Exercise the editor end to end.** Install a packaged VS Code
  extension on Ubuntu and macOS. Check diagnostics, a quick fix, fix-all
  and server restart. Measure edit latency on a larger workspace separately
  from the existing single-file CLI benchmark.

| Client | Specific behavior to verify |
| --- | --- |
| [Claude Code](docs/phase-4.md) | A denied stop retries once. Proposing a rule leaves active policy unchanged. |
| [Codex](docs/codex.md) | Multi-file patches protect every destination and report edits in the correct project. |
| [Gemini CLI](docs/gemini.md) | Trusted project hooks deliver context and handle a repeated stop. |
| [Cursor](docs/cursor.md) | Test the editor and a background agent separately, including the follow-up limit. |
| [GitHub Copilot](docs/copilot.md) | Compare CLI, VS Code and cloud agent cancellation and feedback. |
| [Antigravity CLI](docs/antigravity.md) | Verify next-invocation advice and continuation in a live session before removing the experimental label. |
| [Windsurf Cascade](docs/windsurf.md) | Confirm denied actions and whether the editor displays reports. Verify terminal replay when it hides them. |
| [Cline](docs/cline.md) | Verify structured pushes, cancellation and the documented multi-root limitation. |
| [OpenCode](docs/opencode.md) | The CLI and mock model covered a write and a denial. Verify the idle warning in the TUI and silence for child sessions. |

## Milestone 4 — Freeze the public contract

- [ ] **Publish a compatibility policy.** Define what semantic versioning
  covers for CLI flags and exit codes, JSON fields, rule IDs and defaults,
  config and rule schemas, baseline fingerprints and the JavaScript plugin
  API. Mark experimental features explicitly. Decide how to deprecate a
  field or change a default before doing either.
- [ ] **Test migration from the 0.x series.** Keep a representative older
  config, rules, plugin and baseline as fixtures. Compare findings and exit
  codes before and after upgrading. Document intentional changes, migration
  steps and rollback. Keep old schema URLs working.
- [ ] **Rehearse the release.** Follow the [release guide](docs/release.md).
  Verify version alignment and all six binary packages before the launcher.
  Test fresh-cache `npx` and local installs on Linux, macOS and Windows.
  Record which architectures were run and which were only cross-built.
- [ ] **Cut a release candidate.** Run the full CI matrix, rule fixtures,
  package smoke tests and [single-file performance test](crates/duxit-cli/tests/cli.rs).
  Test a fresh project and an upgrade. Resolve or explicitly document
  compatibility findings before tagging 1.0.0.

## Parallel work and optional features

These can ship independently. The proposed 1.0.0 criteria above do not
depend on marketplace approval, a hosted rules service or another linter.

- **VS Code Marketplace and Open VSX.** Prepare the extension listing and
  packaging checks. Publication needs publisher access. Keep the VSIX
  installation path documented.
- **OpenPurpose.** Start with an opt-in import from a synthetic export
  into reviewable Markdown rules. Test repeat imports, conflicts and
  missing fixtures before deciding whether to add an `openPurpose` setting.
  Local checks must keep working offline.
- **ESLint bridge.** Revisit if teams need Duxit findings inside an existing
  ESLint workflow. Keep one rule engine and compare the results with the CLI.

## How to maintain this roadmap

Keep Duxit standalone and deterministic. Use one engine across entry points,
keep formatting and browser tests separate, and require a person to accept
policy changes. Use synthetic fixtures in the repository. Keep private
project code and organization-specific plugins in their own workspaces.

When a task lands, link its test or verification notes. Move completed work
to the [changelog](CHANGELOG.md) and update the [website](docs/index.html)
and setup guides when user-facing behavior changes.

Older references to numbered decisions, rules and phases in `PLAN.md`
refer to the [original decision log and build plan](https://github.com/Turmz/duxit/blob/851aadfcdf28b86caf4ca70e9851656864913335/PLAN.md).
The implementation reports cover the [parser spike](docs/spike.md),
[rule format](docs/phase-1.md), [policy](docs/phase-2.md),
[cross-file checks](docs/phase-3.md), [agent workflow](docs/phase-4.md)
and [plugins](docs/phase-5.md).
