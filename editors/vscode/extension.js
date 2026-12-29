// Starts `duxit lsp` for TypeScript, HTML (Angular templates), SCSS and CSS:
// one server per workspace folder, each with that folder's duxit.
"use strict";
const fs = require("node:fs");
const path = require("node:path");
const vscode = require("vscode");
const { LanguageClient } = require("vscode-languageclient/node");

/** Workspace folder URI → its client and the duxit it runs. */
const clients = new Map();

/** The duxit for `folder`: the setting, else its npm install, else PATH. */
function command(folder) {
  const set = vscode.workspace.getConfiguration("duxit", folder).get("path");
  if (set) return set;
  // npm workspaces may hoist duxit to a folder above. On Windows `.bin` has
  // only shell and .cmd shims, which need a shell: run the binary itself.
  const rel =
    process.platform === "win32"
      ? ["node_modules", "@duxit", `cli-win32-${process.arch}`, "duxit.exe"]
      : ["node_modules", ".bin", "duxit"];
  for (let dir = folder.uri.fsPath; ; dir = path.dirname(dir)) {
    const bin = path.join(dir, ...rel);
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
      documentSelector: ["html", "typescript", "javascript", "javascriptreact", "typescriptreact", "vue", "svelte", "scss", "css"].map((language) => ({
        scheme: "file",
        language,
        pattern: new vscode.RelativePattern(folder, "**/*"),
      })),
      workspaceFolder: folder,
    },
  );
  clients.set(folder.uri.toString(), { client, cmd });
  try {
    await client.start();
  } catch (e) {
    vscode.window.showErrorMessage(
      `duxit: cannot start \`${cmd} lsp\` for ${folder.name} (${e.message}). Install duxit (npm i -D @duxit/cli) or set duxit.path.`,
    );
  }
}

async function stop(folder) {
  const key = folder.uri.toString();
  const entry = clients.get(key);
  clients.delete(key);
  // A client that failed to start throws on stop: nothing to stop then.
  try {
    await entry?.client.stop();
  } catch {}
}

// VS Code does not wait for async event handlers: run every start and
// stop one after another, so two quick events cannot start two servers.
let queue = Promise.resolve();
function serial(job) {
  queue = queue.then(job, job);
  return queue;
}

function restart() {
  return serial(async () => {
    for (const folder of vscode.workspace.workspaceFolders ?? []) {
      await stop(folder);
      await start(folder);
    }
  });
}

exports.activate = async (context) => {
  context.subscriptions.push(
    vscode.commands.registerCommand("duxit.restart", restart),
    // VS Code also reports a change when it first loads the workspace
    // settings: restart only a folder whose duxit really changed.
    vscode.workspace.onDidChangeConfiguration((e) => {
      if (!e.affectsConfiguration("duxit.path")) return;
      serial(async () => {
        for (const folder of vscode.workspace.workspaceFolders ?? []) {
          if (clients.get(folder.uri.toString())?.cmd === command(folder)) continue;
          await stop(folder);
          await start(folder);
        }
      });
    }),
    vscode.workspace.onDidChangeWorkspaceFolders((e) =>
      serial(async () => {
        for (const folder of e.removed) await stop(folder);
        for (const folder of e.added) await start(folder);
      }),
    ),
  );
  await serial(async () => {
    for (const folder of vscode.workspace.workspaceFolders ?? []) await start(folder);
  });
};

exports.deactivate = async () => {
  await queue;
  for (const { client } of clients.values()) {
    try {
      await client.stop();
    } catch {}
  }
  clients.clear();
};
