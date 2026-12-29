// Runs inside VS Code, with the extension installed from its package: open a
// file, wait for its diagnostic, apply the quick fix, restart the server and
// fix the rest.
"use strict";
const assert = require("node:assert");
const vscode = require("vscode");
const { installed, ours, until } = require("./util");

// VS Code can cancel a call while it is still starting up ("Canceled"):
// try again, and name the step if it still fails.
async function step(name, f) {
  for (let i = 1; ; i++) {
    try {
      return await f();
    } catch (e) {
      if (e?.name !== "Canceled" || i === 5) throw new Error(`${name}: ${e?.message ?? e}`);
      await new Promise((r) => setTimeout(r, 500));
    }
  }
}

exports.run = async () => {
  await step("find the installed extension", installed);
  const uri = vscode.Uri.joinPath(vscode.workspace.workspaceFolders[0].uri, "a.scss");
  await step("open the file", async () =>
    vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri)),
  );
  const [d] = await until("a duxit diagnostic", () => ours(uri).length > 0 && ours(uri));
  assert.strictEqual(typeof d.code === "object" ? d.code.value : d.code, "duxit/no-px");
  // Diagnostics can arrive before the server offers their fixes: ask until it does.
  const offered = (range, kind, matches) =>
    until("a Duxit code action", async () => {
      const actions = await step("ask for code actions", () =>
        vscode.commands.executeCommand("vscode.executeCodeActionProvider", uri, range, kind),
      );
      return actions.find(matches);
    });
  const fix = await offered(d.range, undefined, (a) => a.title.includes("1.5rem"));
  assert.ok(await step("apply the quick fix", () => vscode.workspace.applyEdit(fix.edit)));
  await until("the diagnostic to go away", () => ours(uri).length === 0);
  const text = (await vscode.workspace.openTextDocument(uri)).getText();
  assert.strictEqual(text, ".a { padding: 1.5rem; }\n");

  const edit = new vscode.WorkspaceEdit();
  edit.replace(uri, new vscode.Range(0, 14, 0, 20), "24px 16px");
  edit.insert(uri, new vscode.Position(1, 0), "input { font-size: .875rem; }\n");
  assert.ok(await step("type new problems", () => vscode.workspace.applyEdit(edit)));
  await until("two fixes and a preview", () => ours(uri).length === 3);

  // Restart clears the problems of the old server, and the new one reports
  // them again without an edit. VS Code can send both as one event.
  const counts = [];
  const sub = vscode.languages.onDidChangeDiagnostics(() => counts.push(ours(uri).length));
  await step("restart", () => vscode.commands.executeCommand("duxit.restart"));
  await until("the same problems from a new server", () => counts.at(-1) === 3);
  sub.dispose();
  const kind = "source.fixAll.duxit";
  const all = await offered(ours(uri)[0].range, kind, (a) => a.kind?.value === kind);
  assert.ok(await step("apply all fixes", () => vscode.workspace.applyEdit(all.edit)));
  const [preview] = await until("only the review suggestion to remain", () =>
    ours(uri).length === 1 && ours(uri),
  );
  assert.match(preview.message, /Review only \(not applied\)\n- \.875rem\n\+ 1rem/);
  assert.strictEqual(
    (await vscode.workspace.openTextDocument(uri)).getText(),
    ".a { padding: 1.5rem 1rem; }\ninput { font-size: .875rem; }\n",
  );
  console.log("VS Code extension: diagnostics, quick fix, restart and fix all work");
};
