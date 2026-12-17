// Runs inside VS Code: open a file, wait for duxit's diagnostic, apply its
// quick fix, and wait for the diagnostic to go away.
"use strict";
const assert = require("node:assert");
const vscode = require("vscode");

async function until(what, f) {
  for (let i = 0; i < 150; i++) {
    const v = f();
    if (v) return v;
    await new Promise((r) => setTimeout(r, 200));
  }
  throw new Error(`timed out waiting for ${what}`);
}

const ours = (uri) => vscode.languages.getDiagnostics(uri).filter((d) => d.source === "duxit");

exports.run = async () => {
  const uri = vscode.Uri.joinPath(vscode.workspace.workspaceFolders[0].uri, "a.scss");
  await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
  const [d] = await until("a duxit diagnostic", () => ours(uri).length > 0 && ours(uri));
  assert.strictEqual(typeof d.code === "object" ? d.code.value : d.code, "duxit/no-px");
  const actions = await vscode.commands.executeCommand(
    "vscode.executeCodeActionProvider",
    uri,
    d.range,
  );
  const fix = actions.find((a) => a.title.includes("1.5rem"));
  assert.ok(fix, `no quick fix in ${JSON.stringify(actions.map((a) => a.title))}`);
  assert.ok(await vscode.workspace.applyEdit(fix.edit));
  await until("the diagnostic to go away", () => ours(uri).length === 0);
  const text = (await vscode.workspace.openTextDocument(uri)).getText();
  assert.strictEqual(text, ".a { padding: 1.5rem; }\n");
  console.log("VS Code extension: diagnostic and quick fix work");
};
