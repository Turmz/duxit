# Duxit for VS Code

[Duxit](https://duxit.dev) checks frontend code against rules your team can read and
change. This extension shows its problems while you type.

![Two Duxit problems in an Angular template: a legacy *ngFor directive and an input font size that makes iPhone Safari zoom](https://raw.githubusercontent.com/Turmz/duxit/master/docs/vscode.png)

## Set up

On Ubuntu, macOS and Windows, run this in your project:

```sh
npm install -D @duxit/cli
npx duxit init
```

Then open the project in VS Code. The extension uses the Duxit version that the project
installed, so the editor, your agents and CI give the same answer.

## What you get

- Problems in JavaScript, TypeScript, HTML, CSS, SCSS, Angular, JSX/TSX, Vue and Svelte
  files, from the unsaved text. Each one links to its rule.
- A quick fix for each safe fix, for example `24px` to `1.5rem`.
- **Fix all safe Duxit problems** under **Source Action...**, or on save:

  ```json
  { "editor.codeActionsOnSave": { "source.fixAll.duxit": "explicit" } }
  ```

- **duxit: Restart server** in the Command Palette.

## Settings

| Setting | Meaning |
| --- | --- |
| `duxit.path` | Path to the `duxit` binary. Empty: the project's own install, else `duxit` on PATH. On Windows, PATH must hold `duxit.exe` itself: a global npm install does not put it there. |

Files outside a folder with a `duxit.json` get no problems. The extension is off in
Restricted Mode, because it runs the binary and rules of the project.

[Documentation](https://github.com/Turmz/duxit/blob/master/docs/lsp.md) ·
[Report a problem](https://github.com/Turmz/duxit/issues)
