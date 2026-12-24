// Runs inside VS Code: how long after an edit do Duxit's problems change, in
// a workspace of 3,000 files? This includes VS Code, the extension and the
// server. The CLI benchmark (crates/duxit-cli/tests/cli.rs) is separate.
"use strict";
const assert = require("node:assert");
const path = require("node:path");
const vscode = require("vscode");
const { installed, ours, until } = require("./util");

const SAMPLES = 40;

/** Type in the first line of `rel`, which has a problem in the text `bad`. */
async function measure(rel, bad, good) {
  const uri = vscode.Uri.joinPath(vscode.workspace.workspaceFolders[0].uri, rel);
  const opened = performance.now();
  const doc = await vscode.workspace.openTextDocument(uri);
  await vscode.window.showTextDocument(doc);
  const problem = (on) => {
    const edit = new vscode.WorkspaceEdit();
    edit.replace(uri, doc.lineAt(0).range, on ? bad : good);
    return vscode.workspace.applyEdit(edit);
  };
  await problem(true);
  await until(`the first problem in ${rel}`, () => ours(uri).length === 1);
  const first = performance.now() - opened;

  const times = [];
  for (let i = 0; i < SAMPLES; i++) {
    const want = i % 2; // Remove the problem, then add it again.
    const changed = new Promise((done) => {
      const sub = vscode.languages.onDidChangeDiagnostics(() => {
        if (ours(uri).length !== want) return;
        sub.dispose();
        done(performance.now());
      });
    });
    const start = performance.now();
    assert.ok(await problem(want === 1));
    let timer;
    const late = new Promise((_, fail) => (timer = setTimeout(() => fail(new Error(`${rel}, edit ${i}: no answer in 10 s`)), 10_000)));
    times.push((await Promise.race([changed, late])) - start);
    clearTimeout(timer);
  }
  times.sort((a, b) => a - b);
  const at = (q) => Math.round(times[Math.floor(q * (times.length - 1))]);
  console.log(
    `VS Code latency ${process.platform}-${process.arch}, ${path.basename(rel)}: first problem ${Math.round(first)} ms, then median ${at(0.5)} ms, p95 ${at(0.95)} ms, max ${at(1)} ms (${SAMPLES} edits)`,
  );
}

exports.run = async () => {
  await installed();
  // A long file whose problems need no other file.
  await measure("a.scss", ".a { padding: 24px; }", ".a { padding: 1rem; }");
  // A template: its translation ID is looked up in the workspace.
  const button = (id) => `<section><button type="button" (click)="open()" i18n="@@${id}">Item 1</button>`;
  await measure("src/feature-1/item-1.component.html", button("item.none"), button("item.1"));
};
