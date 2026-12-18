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

Docs: https://github.com/Turmz/duxit

Support: https://buymeacoffee.com/turmz
