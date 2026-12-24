# Duxit in ESLint

> **Experimental.** It can change in any release, and it is not on npm yet.

`@duxit/eslint-plugin` shows Duxit's findings in ESLint: in its output, in CI, and in editors that
only show ESLint. It has no rules. It asks the `duxit` that your project installed, so there is one
rule engine and one `duxit.json`.

If you can run two commands, `npx eslint . && npx duxit check` is faster and simpler. Use the plugin
when a workflow accepts only ESLint.

## Set up

It needs ESLint 9 or later and Node 20.19 or later. Until the package is on npm, build it from this
repository, on Ubuntu or macOS:

```sh
npm pack ./npm/eslint-plugin
```

Then, in your project, with the path of that file:

```sh
npm i -D @duxit/cli eslint ../duxit/duxit-eslint-plugin-0.1.0.tgz
```

Add it to `eslint.config.mjs`:

```js
import duxit from "@duxit/eslint-plugin";

export default [
  // Files that ESLint checks too: its findings and Duxit's.
  { files: ["**/*.{js,ts,tsx}"], plugins: { duxit }, processor: "duxit/check" },
  // Files that ESLint has no parser for: only Duxit's findings.
  { files: ["**/*.{html,css,scss,vue,svelte}"], plugins: { duxit }, processor: "duxit/only" },
];
```

ESLint allows one processor per file. If another plugin already has a processor for `.vue`,
`.svelte` or `.ts` files, leave those files out here and use `npx duxit check` for them.

## What to expect

- **Severity and rules** come from `duxit.json`, including `mode`, `ignore` and the baseline. An
  ESLint `rules` entry cannot change them.
- **Comments:** use Duxit's [ignore comments](rules.md#duxitinvalid-ignore). `eslint-disable` does not hide a Duxit
  finding.
- **Fixes:** `eslint --fix` applies only ESLint's own fixes. Use `npx duxit check --fix`.
- **Columns** count like ESLint's: an emoji is two. The CLI counts it as one.
- **Editors** get findings for unsaved text.
- **Errors:** if Duxit cannot run or cannot load the project, ESLint reports an error. The file never
  looks clean.
- **ESLint's cache:** `--cache` does not know about `duxit.json` or `.duxit/`. Delete
  `.eslintcache` after you change them.
- **Speed:** it starts `duxit` once per file. On the 178 stylesheets and templates of ngx-admin,
  ESLint with the plugin took 2.5 seconds and `duxit check` 0.07 seconds (Linux x64).

## Evidence

`npm test` in `npm/eslint-plugin` runs the plugin in a real ESLint and compares each finding with
`duxit check`: path, line, column, severity and rule. It also covers a baseline, unsaved text, ESLint's
own fixes and a broken `duxit.json`. CI runs it on Linux, macOS and Windows. By hand, it also passed
with ESLint 9.39.5 and with the published 0.6.0 binary, and ngx-admin gave the same 123 findings (path,
line and rule) in both.

## Publish it

Only the owner does this. The package has its own version and is not part of the release workflow.

```sh
cd npm/eslint-plugin
npm login
npm publish --access public
```
