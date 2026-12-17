# duxit for VS Code

Shows [duxit](https://github.com/Turmz/duxit) problems while you type in TypeScript,
Angular templates (HTML) and SCSS/CSS, with quick fixes for safe fixes (for example px → rem).

It runs `duxit lsp`. It uses `node_modules/.bin/duxit` from your project (`npm i -D duxit`),
else `duxit` on PATH, or the `duxit.path` setting.

The project needs a `duxit.json` (`npx duxit init`).
