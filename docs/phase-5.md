# Phase 5: JS rules, npm plugins and npm release

Status: **built, waiting for review.** Branch `phase-5/js-plugins-npm`. PLAN.md §6, Phase 5.

## What is built

1. **JS rules**, run by QuickJS (`rquickjs` 0.15, MIT) inside the duxit binary. No Node
   process runs a check (PLAN.md decision 8).
2. **npm plugins:** `"plugins": ["@opticaal/duxit-rules"]` loads rule files from
   `node_modules`, in the project or a folder above it (a monorepo root).
3. **npm packages:** `duxit` (a small launcher) and one binary package per OS:
   `@duxit/cli-linux-x64`, `-linux-arm64`, `-darwin-x64`, `-darwin-arm64`. Linux binaries
   are static (musl), so they run on any distribution.
4. **`@opticaal/duxit-rules`:** rules 9 and 10 moved from `.duxit/rules/` into a plugin
   package, plus one JS rule. In this repo it is a synthetic copy in
   `tests/corpus/node_modules/@opticaal/duxit-rules/` (decision 27).

## Writing a JS rule

A JS rule is still one Markdown file: the function goes in a ` ```js rule ` block, and the check
block names it. A plain ` ```js ` block is only an example in the text.

````md
---
id: team/clickable-needs-keyboard
severity: error
---
Why the rule exists.

```check
js: check
```

```js rule
function check(file, report) {
  for (const el of file.elements) {
    const click = el.attrs.find((a) => a.name === '(click)');
    if (click && el.name !== 'button') report(click, 'use a <button>');
  }
}
```

```fail
<div (click)="open()">Open</div>
```

```pass
<button (click)="open()">Open</button>
```
````

`check(file, report)` is called once per file the rule applies to.

| `file.` | What |
|---|---|
| `path`, `lang` | Path from the project root; `html`, `ts`, `scss` or `css`. |
| `source` | The whole file. |
| `options` | The rule's options, with `duxit.json` values applied. |
| `elements` | Template elements: `{name, start, end, attrs: [{name, value, start, end}]}`. Inline templates in `.ts` files too. |
| `imports` | TS imports: `{source, start, end}`. |
| `calls` | TS calls: `{name, member, args, start, end}` (`args`: string values, else `null`). |

`start` and `end` are offsets in `file.source` in UTF-16 code units, as JS string indexes
count them (`file.source.slice(el.start, el.end)` is the element), also for inline templates,
so a report points into the `.ts` file. `report(node, message, fix)` takes anything with
whole-number `start` and `end`. With no `message`, the rule's `message:` is used. `fix` is the
replacement text; it is applied by `--fix` only when the rule has `fix: safe`. The function
must be synchronous: an `async` function is an error.

A rule that throws, reports outside the file or runs longer than 1 s per file gives one
problem under the built-in rule `duxit/rule-error` instead of a crash. It is never baselined,
and its fixtures fail in `test-rules`.

## Making a plugin

A plugin is an npm package with rule files:

```json
{
  "name": "@acme/duxit-rules",
  "version": "1.0.0",
  "files": ["rules"],
  "duxit": { "rules": "rules" }
}
```

- Rule ids use the package's scope (`acme/...`). `duxit/...` ids are refused.
- `duxit test-rules` runs the fixtures of every plugin the project loads.
- A plugin in `plugins` that is not installed stops the check (exit 2). Its rules must
  not stop running without anyone seeing it.
- `duxit test-rules` lists each broken plugin rule on its own line, with its path.

## Install from npm (after the first release)

```sh
npm i -D duxit
npx duxit init --agent claude
```

On an npm install, `init --agent claude` writes hooks that run
`"$CLAUDE_PROJECT_DIR"/node_modules/.bin/duxit`, so duxit does not need to be on PATH. In a
workspace where npm hoists duxit to a folder above, the path goes up to it
(`"$CLAUDE_PROJECT_DIR"/../../node_modules/.bin/duxit`). Run `init --agent claude` again after
you add or remove the npm package: it updates the command in the hooks.

The npm `.bin/duxit` is a small Node launcher. Measured once on linux-x64, one hook call took
2.4 ms with the binary itself and 39 ms through the launcher (Node start-up, median of 30).
That is per edit and per stop, so it is noticeable but small.

## Release (owner)

1. On npmjs.com, create the organization `duxit` (free for public packages). The binary
   packages are `@duxit/cli-*`.
2. Create an npm access token that can publish, and save it in GitHub as the repository
   secret `NPM_TOKEN` (Settings → Secrets and variables → Actions).
3. Set the version in `Cargo.toml` (`[workspace.package] version`) and in every
   `npm/*/package.json`. `node npm/check.js` tells you if they differ.
4. Push a tag `v<version>`, for example `v0.1.0`. `.github/workflows/release.yml` first
   checks that the tag matches the versions, then builds the 4 binaries. linux-x64 and
   darwin-arm64 are published to a test registry, installed and run; linux-arm64 (cross-built
   with zig) and darwin-x64 (cross-built on arm64) are built only. Then
   `scripts/npm-publish.sh` publishes the packages. A version that is already on npm is
   skipped, so you can run a failed release again ("Re-run failed jobs").
5. There is no npm provenance: npm gives it only to builds from public repositories. Add
   `--provenance` to `scripts/npm-publish.sh` and `id-token: write` to the publish job if the
   repository becomes public.

## Dogfooding in the Opticaal repo (owner)

1. Copy `tests/corpus/node_modules/@opticaal/duxit-rules/` to `packages/duxit-rules/` in
   your repo. Keep `"private": true`.
2. Add it as a dev dependency of the root (`"@opticaal/duxit-rules": "file:packages/duxit-rules"`
   or your workspace protocol) and run `npm install`.
3. In `duxit.json`: `"plugins": ["@duxit/angular", "@opticaal/duxit-rules"]`, and set
   `"opticaal/known-op-token": { "sources": ["packages/config/style-dictionary-config/dist/style-dictionary.css"] }`.
4. In CI: `npx duxit check` (with `fetch-depth: 0`, see `docs/phase-4.md`).

## Acceptance (PLAN.md §6, Phase 5)

| Check | Status |
|---|---|
| `npm i -D duxit` works on Ubuntu and macOS | CI job `npm install (ubuntu-latest / macos-latest)` publishes all packages with `scripts/npm-publish.sh` to a local Verdaccio registry, runs `npm install duxit` plus the plugin in a fresh project, checks that npm picked only the binary package for the machine, and runs `duxit`. From npmjs.com: after the first release. |
| One JS rule runs with no Node process | `opticaal/clickable-needs-keyboard` runs in QuickJS inside the binary; the same CI job checks its 2 corpus problems. |
| CI in the owner's repo runs `npx duxit check` | After the first release; steps above. |

## Decisions I made (please confirm or change)

1. JS engine: QuickJS through `rquickjs` (as in decision 8), not Boa: it is faster and
   more complete; both are maintained and MIT.
2. The JS function lives in the rule file (` ```js rule ` block), not in a separate `.js` file,
   so one file still holds text, check, code and fixtures (proposals and plugins stay one
   file per rule).
3. The JS API gives the facts duxit already parses (elements, attributes, imports, calls),
   not the full syntax tree. A full tree can come later without breaking this API.
4. A plugin that is not installed is now an error (before: a note).
5. Binary packages are `@duxit/cli-<os>-<cpu>` (needs the npm org `duxit`), like Biome's
   `@biomejs/cli-*`. Linux builds are static (musl).
6. The version starts at 0.1.0 (decision 28) and must match in Cargo and npm.

## Known gaps

- Each JS rule runs in a new QuickJS runtime per file (about a millisecond). The
  `shortcut:` comment in `js.rs` says when to keep one per thread.
- JS rules do not get SCSS facts or template expressions yet.
- `release.yml` has not run yet; the first tag is its first test. linux-arm64 and darwin-x64
  are cross-built and not run in the release job. The linux-arm64 zig build was checked
  locally (a static aarch64 binary), but not run.
- Cross-file facts (`index`) for the push check still come from disk, not from the commit.
