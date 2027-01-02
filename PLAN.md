# Duxit roadmap

**[Duxit 1.0.0](https://github.com/Turmz/duxit/releases/tag/v1.0.0) shipped on December 28, 2026.**
It’s the first stable release and the current [npm release](https://www.npmjs.com/package/@duxit/cli).
Under the [1.x compatibility policy](docs/compatibility.md), a minor or patch
upgrade must not silently change what blocks a merge.

[Release notes](CHANGELOG.md#100) · [Upgrading from 0.x](docs/migration.md) · [Original 1.0 roadmap](https://github.com/Turmz/duxit/blob/v1.0.0/PLAN.md)

## Next patch

The [release audit fixes](https://github.com/Turmz/duxit/pull/79) are on
`master`. They landed **after 1.0.0** and are [unreleased](CHANGELOG.md#unreleased).
They cover unsafe CSS conversions, missed Git changes, agent hooks, configuration
files and the GitHub Action.

- [ ] **Verify npm publishing.** Follow the [Trusted Publishing guide](docs/release.md#token-and-trusted-publishing)
  for the launcher and six platform packages. Check provenance on all seven after publishing.
- [ ] **Ship the audit fixes.** Run the [release rehearsal](docs/release.md#rehearse-a-release),
  publish the patch and verify fresh installs on Linux, macOS and Windows
  with the [published package checks](.github/workflows/published.yml).

## Proposed priorities for 1.x

These priorities can change with feedback from projects using Duxit.

- [ ] **Test upgrades from 1.0.0.** Add a 1.0.0 project to the
  [migration fixtures](tests/migration/). Compare findings, baseline matches
  and exit codes before and after an upgrade. Document any intended differences.
- [ ] **Verify the remaining agent integrations in live sessions.** Six CLI
  clients have [live coverage](docs/clients.md#live-sessions). Cursor, Windsurf,
  Antigravity, Copilot in VS Code and the cloud, and Cline in VS Code still rely
  on [replayed events](docs/clients.md#replayed-only). Record the client version,
  OS and outcome for each live check.
- [ ] **Reduce false syntax errors.** Reproduce the [known failures](docs/release.md#known-limits)
  in files with server-side templates. Follow the [triage process](docs/triage.md)
  and pair each regression test with a case that should still report an error.
- [ ] **Make the VS Code extension easier to install.** Follow the
  [publishing steps](docs/release.md#publish-the-vs-code-extension-owner) for
  VS Code Marketplace and Open VSX. Keep [manual VSIX installation](docs/lsp.md#vs-code-and-cursor)
  available.

## Experimental features

The [compatibility policy](docs/compatibility.md#experimental-features) explains
how features graduate from experimental status. These are the remaining checks.

| Feature | What to verify |
| --- | --- |
| [Antigravity CLI](docs/antigravity.md) | Confirm that advice reaches the next invocation and the agent can continue a live session. |
| [OpenPurpose import](docs/openpurpose.md) | Test an export from a running server. Check that repeated imports handle conflicts and leave active rules unchanged until a person accepts a proposal. |
| [ESLint plugin](docs/eslint.md) | Publish the plugin separately and compare its findings with the project’s own Duxit CLI after a fresh install. |
| [Unslop](docs/unslop.md) | Review false positives on real projects before settling on default severities and options. |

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
