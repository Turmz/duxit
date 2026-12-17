// Starts `duxit lsp` for TypeScript, HTML (Angular templates), SCSS and CSS.
"use strict";
const fs = require("node:fs");
const path = require("node:path");
const vscode = require("vscode");
const { LanguageClient } = require("vscode-languageclient/node");

let client;

/** The duxit to run: the setting, else an npm install, else PATH. */
function command() {
  const set = vscode.workspace.getConfiguration("duxit").get("path");
  if (set) return set;
  for (const folder of vscode.workspace.workspaceFolders ?? []) {
    // npm workspaces may hoist duxit to a folder above.
    for (let dir = folder.uri.fsPath; ; dir = path.dirname(dir)) {
      const bin = path.join(dir, "node_modules", ".bin", "duxit");
      if (fs.existsSync(bin)) return bin;
      if (path.dirname(dir) === dir) break;
    }
  }
  return "duxit";
}

async function start() {
  client = new LanguageClient(
    "duxit",
    "duxit",
    { command: command(), args: ["lsp"] },
    {
      documentSelector: ["html", "typescript", "scss", "css"].map((language) => ({
        scheme: "file",
        language,
      })),
      // Rules, config and translations change problems in other files.
      synchronize: {
        fileEvents: vscode.workspace.createFileSystemWatcher("**/{duxit.json,.duxit/**,*.xlf}"),
      },
    },
  );
  await client.start();
}

exports.activate = async (context) => {
  context.subscriptions.push(
    vscode.commands.registerCommand("duxit.restart", async () => {
      await client?.stop();
      await start();
    }),
  );
  try {
    await start();
  } catch (e) {
    vscode.window.showErrorMessage(
      `duxit: cannot start \`${command()} lsp\` (${e.message}). Install duxit (npm i -D duxit) or set duxit.path.`,
    );
  }
};

exports.deactivate = () => client?.stop();
