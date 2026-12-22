// Opens a real VS Code with the extension and a small duxit project, and
// runs test/suite.js inside it. Usage: node test/run.js <duxit binary>
"use strict";
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { runTests } = require("@vscode/test-electron");

(async () => {
  const bin = path.resolve(process.argv[2]);
  const ws = fs.mkdtempSync(path.join(os.tmpdir(), "duxit-vscode-"));
  fs.writeFileSync(path.join(ws, "duxit.json"), JSON.stringify({ plugins: ["@duxit/angular", "@duxit/standard-rules"] }));
  fs.writeFileSync(path.join(ws, "a.scss"), ".a { padding: 24px; }\n");
  fs.mkdirSync(path.join(ws, ".vscode"));
  fs.writeFileSync(path.join(ws, ".vscode", "settings.json"), JSON.stringify({ "duxit.path": bin }));
  await runTests({
    // The oldest VS Code that package.json allows, so a new release cannot
    // break this test.
    version: "1.91.0",
    extensionDevelopmentPath: path.resolve(__dirname, ".."),
    extensionTestsPath: path.resolve(__dirname, "suite.js"),
    launchArgs: [ws, "--disable-extensions", "--disable-workspace-trust"],
  });
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
