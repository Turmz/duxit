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

const ours = (uri) => vscode.languages.getDiagnostics(uri).filter((d) => d.source === "duxit");

exports.run = async () => {
  const uri = vscode.Uri.joinPath(vscode.workspace.workspaceFolders[0].uri, "a.scss");
  await step("open the file", async () =>
    vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri)),
  );
  const [d] = await until("a duxit diagnostic", () => ours(uri).length > 0 && ours(uri));
  assert.strictEqual(typeof d.code === "object" ? d.code.value : d.code, "duxit/no-px");
  // The server may still be (re)starting: ask until the fix is offered.
  let fix;
  for (let i = 0; i < 50 && !fix; i++) {
    const actions = await step("ask for quick fixes", () =>
      vscode.commands.executeCommand("vscode.executeCodeActionProvider", uri, d.range),
    );
    fix = actions.find((a) => a.title.includes("1.5rem"));
    if (!fix) await new Promise((r) => setTimeout(r, 200));
  }
  assert.ok(fix, "no duxit quick fix after 10 s");
  assert.ok(await step("apply the quick fix", () => vscode.workspace.applyEdit(fix.edit)));
  await until("the diagnostic to go away", () => ours(uri).length === 0);
  const text = (await vscode.workspace.openTextDocument(uri)).getText();
  assert.strictEqual(text, ".a { padding: 1.5rem; }\n");

  // Restart starts the server again: the problem comes back when typed.
  await step("restart", () => vscode.commands.executeCommand("duxit.restart"));
  const edit = new vscode.WorkspaceEdit();
  edit.replace(uri, new vscode.Range(0, 14, 0, 20), "24px 16px");
  edit.insert(uri, new vscode.Position(1, 0), "input { font-size: .875rem; }\n");
  assert.ok(await step("type a new problem", () => vscode.workspace.applyEdit(edit)));
  await until("two fixes and a preview after restart", () => ours(uri).length === 3);
  const kind = "source.fixAll.duxit";
  const actions = await step("ask for Duxit fixes across the file", () =>
    vscode.commands.executeCommand("vscode.executeCodeActionProvider", uri, ours(uri)[0].range, kind),
  );
  const all = actions.find((a) => a.kind?.value === kind);
  assert.ok(all, "missing Duxit fix-all action");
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
