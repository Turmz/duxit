# Duxit roadmap to 1.0.0

A team should be able to adopt Duxit on an existing frontend, teach it a
project rule, and trust the result from the first edit through CI. **1.0.0
means teams can upgrade without silently changing what blocks a merge.**

The milestones below are proposed priorities. Each checkbox describes a
result we can verify. The order can change as we learn from real projects.

**Release check.** npm has the [launcher](https://www.npmjs.com/package/@duxit/cli)
and all six platform packages at 0.6.0. The [release guide](docs/release.md#record)
records what ran on each platform, and the one owner step for npm Trusted
Publishing before the current token expires in January 2027.

## Where we are

The [0.6.0 source](https://github.com/Turmz/duxit/tree/v0.6.0) includes the
following capabilities. See the [changelog](CHANGELOG.md) for release history.

| Area | Implemented |
| --- | --- |
| Frontend checks | JavaScript, TypeScript, HTML, CSS, SCSS, Angular, JSX/TSX, Vue and Svelte. The [cross-file index](docs/phase-3.md) connects components, translations and style tokens. |
| Rules | [Markdown rules with fixtures](docs/rules.md), embedded [JavaScript checks](docs/rule-api.md) and [npm plugins](docs/phase-5.md), built-in standard and Angular rules, and optional [Unslop](docs/unslop.md) checks. |
| Adoption | Advisory and strict modes, baselines, scoped exceptions with reasons, safe fixes, terminal reports, JSON and [GitHub annotations](docs/github-action.md). |
| Editors and agents | [LSP and VS Code](docs/lsp.md), [MCP](docs/mcp.md), rule proposals with human acceptance and nine [native integrations](README.md#where-it-runs). Client capabilities vary. |
| Distribution | One Rust CLI and an npm launcher with six platform packages for Linux, macOS and [Windows](docs/windows.md) on x64 and arm64. |

## Milestone 1 — Make checks reproducible

A developer should be able to explain why an editor, a push hook and CI
agree or differ. Tackle each source of disagreement in a separate PR.

- [x] **Package the schemas.** The [Pages build](scripts/pages.mjs) checks
  both public paths against the CLI schemas’ `$id` values. [CI](editors/vscode/test/schemas.js)
  tests a fresh `duxit.json` and rule front matter with VS Code’s JSON service.
- [x] **Confirm the first deployment.** The [Pages run](https://github.com/Turmz/duxit/actions/runs/50823877555)
  verified the live [config](https://duxit.dev/schema/v0.json) and
  [rule](https://duxit.dev/schema/rule.v0.json) schemas against the deployed commit.
- [x] **Check the commit being pushed.** The [push hook](crates/duxit-cli/src/agent.rs)
  pins outgoing files and their cross-file facts to the same commit.
  [Agent tests](crates/duxit-cli/tests/agent.rs) compare clean and dirty
  trees for translations, imported tokens and component keyboard handlers,
  including deleted files and a warm working-tree cache.
- [x] **Cover policy inputs too.** [Hook tests](crates/duxit-cli/tests/agent.rs)
  cover committed config, ignores, baselines, project rules and missing
  plugins. See [plugin resolution on push](docs/phase-4.md#cross-file-checks-on-push).
- [x] **Exercise the upgrade path.** The [npm smoke test](scripts/baseline-adoption.mjs)
  follows a project from advisory mode through baselining, a Codex edit
  and strict CI. A [local stylesheet trial](docs/adoption.md#verification)
  confirmed only the new error blocked. Check private plugin installation
  and CI wiring separately in each consuming project.

## Milestone 2 — Show fixes people can review

Keep automatic fixes safe. Give people and agents a way to inspect a proposed
change when applying it automatically could alter behavior.

- [x] **Define a review-only suggestion.** The [CLI tests](crates/duxit-cli/tests/cli.rs)
  cover the input font preview, its JSON range and replacement, and a safe
  edit in the same file. See [the rule API](docs/rule-api.md#fixes) for `fix: patch`.
- [x] **Carry the distinction into clients.** [LSP tests](crates/duxit-cli/tests/lsp.rs)
  cover inline templates, Unicode, CRLF, overlapping edits and stale source.
  [VS Code Fix All](editors/vscode/test/suite.js) skips previews. MCP and
  Codex tests verify that previews are labeled and source stays unchanged.
- [x] **Check cross-file rule quality.** [Token tests](crates/duxit-cli/tests/cli.rs)
  distinguish import-only SCSS from ordinary modules. [Push tests](crates/duxit-cli/tests/agent.rs)
  distinguish a nested template’s component from an unrelated handler.
- [x] **Improve rule quality from real findings.** The [triage](docs/triage.md)
  of three public Angular projects fixed false syntax errors for Tailwind
  and CommonJS, removed test files from `no-join-comma` and made it a warning. Each fix has
  a failing example and a valid counterexample. A second
  triage of nine React, Vue and Svelte projects cut the files with a syntax
  error from 93 to 4. Repeat the triage for new reports.
- [x] **Set the JavaScript rule API boundary.** The [rule API](docs/rule-api.md)
  documents facts per file type, locations, reporting, fixes and limits.
  A [contract test](crates/duxit-cli/tests/cli.rs) (`js_rule_api_contract`)
  checks facts, reports and fixes, and the corpus plugin fixtures run unchanged.
  No corpus rule needs SCSS or template-expression facts, so none were added.

## Milestone 3 — Prove the integrations

- [x] **Record client evidence.** [Client evidence](docs/clients.md) has
  live sessions of six command-line clients: versions, OS, steps and results
  for a clean edit, a violation, a protected write, a strict push, a stop and
  repeated setup. A [script](scripts/live/clients.mjs) repeats them.
- [ ] **Check the clients that need an account or a desktop editor.** Cursor,
  Copilot in VS Code and the cloud, Antigravity, Windsurf and Cline in VS Code
  have replayed events only. The same page lists what to check in each.
- [x] **Verify MCP with real clients.** Claude Code and Gemini CLI gave the
  CLI's findings for a [saved file and an unsaved draft](docs/mcp.md#real-clients).
  The default server cannot propose rules, and a proposal waits for a person.
- [x] **Exercise the editor end to end.** [CI](editors/vscode/test/run.js)
  installs the packaged extension in VS Code on Ubuntu, macOS and Windows and
  checks diagnostics, a quick fix, fix-all and server restart. It also prints the
  [edit latency](docs/lsp.md#edit-latency) in a workspace of 3,000 files.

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
| [OpenCode](docs/opencode.md) | Covered live: a write, a denial, the idle warning in the TUI and silence for child sessions. |

## Milestone 4 — Freeze the public contract

- [x] **Publish a compatibility policy.** The [policy](docs/compatibility.md)
  covers CLI flags and exit codes, JSON fields, rule IDs and defaults,
  schemas, baselines and the JavaScript rule API. It marks Antigravity
  hooks and `@duxit/unslop` as experimental, and defines deprecation and
  default changes.
- [x] **Test migration from the 0.x series.** A [0.4.2 project](tests/migration/v0.4.2/)
  keeps its config, rules, plugin and baseline. The [migration test](crates/duxit-cli/tests/cli.rs)
  (`upgrade_from_0_4_2_changes_only_documented_findings`) compares findings
  and the exit code with those 0.4.2 reported. The [upgrade guide](docs/migration.md)
  lists intentional changes, steps and a rollback checked with the 0.4.2
  binary. The schema URLs are unchanged. Add a fixture for each later
  minor release.
- [x] **Rehearse the release.** The [release workflow](.github/workflows/release.yml)
  can run without publishing, and runs all six binaries on their own platform.
  [Published packages](.github/workflows/published.yml) tests fresh-cache `npx`
  and local installs from npm on the same six. See the [record](docs/release.md#record).
- [x] **Prepare the release candidate.** The version is 1.0.0-rc.3. The
  [release checks](docs/release.md#release-candidate) record the tests, a fresh
  project, upgrades from 0.4.2 and [0.6.0](tests/migration/v0.6.0/), rollback,
  performance and the known limits. Candidates go to npm's `next` tag.
- [ ] **Publish the candidate, then 1.0.0.** Only the owner can tag. Resolve
  the open review comments first.

## Parallel work and optional features

These can ship independently. The proposed 1.0.0 criteria above do not
depend on marketplace approval, a hosted rules service or another linter.

- **VS Code Marketplace and Open VSX.** The listing is ready and CI
  [checks the package](editors/vscode/test/package.js). The owner publishes it:
  see the [steps](docs/release.md#publish-the-vs-code-extension-owner). The
  [VSIX installation](docs/lsp.md#vs-code-and-cursor) stays documented.
- **OpenPurpose.** [`duxit import`](docs/openpurpose.md) turns a synthetic
  export into proposals. [Tests](crates/duxit-cli/tests/import.rs) cover repeat
  imports, conflicts and missing fixtures. There is no `openPurpose` setting:
  local checks stay offline and policy changes stay in pull requests.
- **ESLint bridge.** An experimental [ESLint plugin](docs/eslint.md) shows the
  findings of the project's own `duxit`. It has no rules.
  [Tests](npm/eslint-plugin/test/plugin.test.js) compare it with the CLI. The
  owner publishes it to npm.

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
