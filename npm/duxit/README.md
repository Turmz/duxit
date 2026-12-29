# duxit

Fast checks for JavaScript, TypeScript, Angular, React, Vue, Svelte, CSS and SCSS.
One Rust binary: no Node process runs the checks.

## Try without adding a dependency

From the project root, run `init` once if you do not have a `duxit.json`.
It creates the config and a folder for local rules.

```sh
npx --yes @duxit/cli@latest init
npx --yes @duxit/cli@latest check
```

## Install in a project

```sh
npm i -D @duxit/cli
npx duxit init
npx duxit check
```

## Custom rules

Run `npx duxit test-rules` to check your Markdown rule fixtures. See the
[pattern reference](https://github.com/Turmz/duxit/blob/master/docs/patterns.md)
for template selectors, script checks and stylesheet examples.

## Coding agents

Run `npx duxit init --agent <name>` in the workspace root. Choose `claude`,
`codex`, `gemini`, `cursor`, `copilot`, `antigravity` (experimental),
`windsurf`, `cline` or `opencode`. Review the generated files before
enabling the integration. See the [agent setup guides](https://duxit.dev/#agents).

Put file-specific [review questions](https://github.com/Turmz/duxit/blob/master/docs/review.md)
in `.duxit/review/*.md` for post-edit hooks and MCP. To require a matching
test file, use the [test-file-exists rule](https://github.com/Turmz/duxit/blob/master/docs/examples/test-file-exists.md).

[Documentation](https://github.com/Turmz/duxit)

Support: https://buymeacoffee.com/turmz
