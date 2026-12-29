"use strict";
const assert = require("node:assert");
const path = require("node:path");
const vscode = require("vscode");
const { name, publisher } = require("../package.json");

exports.until = async function until(what, f) {
  for (let i = 0; i < 150; i++) {
    const v = await f();
    if (v) return v;
    await new Promise((r) => setTimeout(r, 200));
  }
  throw new Error(`timed out waiting for ${what}`);
};

exports.ours = (uri) => vscode.languages.getDiagnostics(uri).filter((d) => d.source === "duxit");

/** Fails unless the running extension is the one installed from the .vsix. */
exports.installed = async () => {
  const ext = vscode.extensions.getExtension(`${publisher}.${name}`);
  assert.ok(ext, "the extension is not installed");
  const real = require("node:fs").realpathSync.native;
  assert.strictEqual(path.dirname(real(ext.extensionPath)), real(process.env.DUXIT_EXTENSIONS_DIR));
  await ext.activate();
};
