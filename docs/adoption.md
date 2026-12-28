# Adopt Duxit on an existing project

A baseline lets you fix existing findings gradually while checking new work
in strict mode. Record it on a clean checkout before starting a feature.
Otherwise the baseline can include the change you meant to check.

## Record existing findings

Install Duxit in the project and run `init` if you do not have a
`duxit.json` yet. The generated configuration starts in advisory mode.

```sh
npm install -D @duxit/cli
npx duxit init
npx duxit check --cap 0
```

Review the findings, choose the rules you want, then run
`npx duxit baseline`. Inspect `.duxit/baseline.json` before committing it.
It contains paths and diagnostic messages. Fix any invalid `duxit-ignore`
comments that the command reports as unrecorded. They can still block
the first strict check.

Set `"mode": "strict"` in
`duxit.json`, keeping the other settings, and run `npx duxit check` again.
Commit the config, baseline and project rules together so colleagues and
[CI](github-action.md) use the same policy.

## Verify the change

This example needs the plugin `@duxit/no-px`. Add it to `plugins` in `duxit.json` before you
record the baseline. Suppose you started with this line in `cart.scss`.

```scss
.cart { padding: 8px; }
```

To verify the post-edit row, run `npx duxit init --agent codex` yourself
and follow the [Codex hook setup](codex.md) to review and approve the
hooks. Ask Codex to make the edit below using `apply_patch`. For the CLI
checks alone, you can make the edit yourself.

After recording the baseline, add `.total { margin: 4px; }` above that line.
Duxit recognizes the original finding even though its line number changed.

| Check | Original padding | New margin | Result |
| --- | --- | --- | --- |
| Post-edit hook | Baseline warning | Advice about the error | Editing continues |
| `npx duxit check` | Baseline warning | Error | Exit 1 |
| `npx duxit check --format github` | Warning annotation | Error annotation | Exit 1 |
| After changing the margin to `0.25rem` | Baseline warning | Resolved | Exit 0 |

Only new **errors** block strict checks at completion, push and CI.
Warning rules stay nonblocking. Avoid regenerating the baseline to pass a
failing check. Review baseline changes separately when retiring old findings.
See [fingerprinting and exceptions](phase-2.md) for matching details.

## Verification

The [npm smoke test](../scripts/baseline-adoption.mjs) runs this sequence
in a temporary project on Linux, macOS and Windows. It replays a Codex
post-edit event and checks the GitHub annotation output. It does not
require a live agent session.

A separate local run with the published 0.4.2 CLI on Linux x64 used copies
of 326 real SCSS files with anonymized filenames and the default plugins.
All 104 existing findings became baseline warnings. Adding one violation
produced edit advice, 104 warning annotations and one blocking error.
Removing that violation restored exit 0 without changing the baseline.
This exercise covered stylesheets only.
