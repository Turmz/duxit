// Starts `duxit lsp` for TypeScript, HTML (Angular templates), SCSS and CSS:
// one server per workspace folder, each with that folder's duxit.
"use strict";
const fs = require("node:fs");
const path = require("node:path");
const vscode = require("vscode");
const { LanguageClient } = require("vscode-languageclient/node");

/** Workspace folder URI → its client. */
const clients = new Map();

/** The duxit for `folder`: the setting, else its npm install, else PATH. */
function command(folder) {
  const set = vscode.workspace.getConfiguration("duxit", folder).get("path");
  if (set) return set;
  // npm workspaces may hoist duxit to a folder above.
  for (let dir = folder.uri.fsPath; ; dir = path.dirname(dir)) {
    const bin = path.join(dir, "node_modules", ".bin", "duxit");
    if (fs.existsSync(bin)) return bin;
    if (path.dirname(dir) === dir) return "duxit";
  }
}

async function start(folder) {
  const cmd = command(folder);
  // The server watches duxit.json and rule files itself (it registers them).
  const client = new LanguageClient(
    "duxit",
    `duxit (${folder.name})`,
    { command: cmd, args: ["lsp"], options: { cwd: folder.uri.fsPath } },
    {
      documentSelector: ["html", "typescript", "scss", "css"].map((language) => ({
        scheme: "file",
        language,
        pattern: new vscode.RelativePattern(folder, "**/*"),
      })),
      workspaceFolder: folder,
    },
  );
  clients.set(folder.uri.toString(), client);
  try {
    await client.start();
  } catch (e) {
    vscode.window.showErrorMessage(
      `duxit: cannot start \`${cmd} lsp\` for ${folder.name} (${e.message}). Install duxit (npm i -D duxit) or set duxit.path.`,
    );
  }
}

async function stop(folder) {
  const key = folder.uri.toString();
  const client = clients.get(key);
  clients.delete(key);
  // A client that failed to start throws on stop: nothing to stop then.
  try {
    await client?.stop();
  } catch {}
}

async function restart() {
  for (const folder of vscode.workspace.workspaceFolders ?? []) {
    await stop(folder);
    await start(folder);
  }
}

exports.activate = async (context) => {
  if (process.platform === "win32") {
    vscode.window.showWarningMessage("duxit has no Windows build yet.");
    return;
  }
  context.subscriptions.push(
    vscode.commands.registerCommand("duxit.restart", restart),
    vscode.workspace.onDidChangeConfiguration((e) => {
      if (e.affectsConfiguration("duxit.path")) restart();
    }),
    vscode.workspace.onDidChangeWorkspaceFolders(async (e) => {
      for (const folder of e.removed) await stop(folder);
      for (const folder of e.added) await start(folder);
    }),
  );
  for (const folder of vscode.workspace.workspaceFolders ?? []) await start(folder);
};

exports.deactivate = async () => {
  for (const client of clients.values()) {
    try {
      await client.stop();
    } catch {}
  }
  clients.clear();
};
