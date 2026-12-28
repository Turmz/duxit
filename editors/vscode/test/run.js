// Packages the extension and installs it in a real VS Code with a clean profile and
// runs a suite inside it. Usage:
//   node test/run.js <duxit binary> [suite|latency]
// VSCODE_PATH: a VS Code executable to use in place of the download.
"use strict";
const { execSync, spawnSync } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { downloadAndUnzipVSCode, resolveCliPathFromVSCodeExecutablePath, runTests } = require("@vscode/test-electron");

const write = (root, rel, text) => {
  fs.mkdirSync(path.dirname(path.join(root, rel)), { recursive: true });
  fs.writeFileSync(path.join(root, rel), text);
};

/** A workspace of 3,000 files, with cross-file facts to look up. */
function large(ws) {
  const messages = [];
  for (let i = 0; i < 1000; i++) {
    const dir = `src/feature-${i % 50}/item-${i}`;
    messages.push(`<trans-unit id="item.${i}"><source>Item ${i}</source><target>Item ${i}</target></trans-unit>`);
    write(ws, `${dir}.component.ts`, `import { Component } from "@angular/core";\n@Component({ selector: "app-item-${i}", templateUrl: "./item-${i}.component.html" })\nexport class Item${i} { open(): void {} }\n`);
    write(ws, `${dir}.component.html`, `<section>\n  <button type="button" (click)="open()" i18n="@@item.${i}">Item ${i}</button>\n</section>\n`);
    write(ws, `${dir}.component.scss`, `.item-${i} { padding: 1rem; color: var(--app-color-${i}); }\n`);
  }
  write(ws, "src/locale/messages.nb.xlf", `<xliff version="1.2"><file source-language="en" target-language="nb"><body>\n${messages.join("\n")}\n</body></file></xliff>\n`);
  // A long file, to type in: 1,000 rules.
  write(ws, "a.scss", ".a { padding: 1rem; }\n" + Array.from({ length: 1000 }, (_, i) => `.b${i} { margin: 1rem; }\n`).join(""));
}

(async () => {
  const bin = path.resolve(process.argv[2]);
  const suite = process.argv[3] ?? "suite";
  const work = fs.mkdtempSync(path.join(os.tmpdir(), "duxit-vscode-"));
  const ws = path.join(work, "workspace");
  write(ws, "duxit.json", JSON.stringify({ plugins: ["@duxit/no-px", "@duxit/angular", "@duxit/standard-rules"] }));
  if (suite === "latency") large(ws);
  else write(ws, "a.scss", ".a { padding: 24px; }\n");
  write(ws, ".vscode/settings.json", JSON.stringify({ "duxit.path": bin }));

  // The oldest VS Code that package.json allows, so a new release cannot
  // break this test.
  const vscodeExecutablePath = process.env.VSCODE_PATH || (await downloadAndUnzipVSCode("1.91.0"));
  const extensions = path.join(work, "extensions");
  const profile = [`--extensions-dir=${extensions}`, `--user-data-dir=${path.join(work, "user")}`];
  const cli = resolveCliPathFromVSCodeExecutablePath(vscodeExecutablePath);
  const vsix = path.resolve(__dirname, "../duxit.vsix");
  const quote = (s) => (process.platform === "win32" ? `"${s}"` : s);
  // Always package again: an old .vsix would test old code.
  execSync("npm run package", { cwd: path.join(__dirname, ".."), stdio: "inherit" });
  const install = spawnSync(quote(cli), [...profile, "--no-sandbox", "--install-extension", vsix].map(quote), {
    encoding: "utf8",
    shell: process.platform === "win32",
  });
  console.log(install.stdout, install.stderr);
  if (install.status !== 0) throw new Error(`cannot install ${vsix}: ${install.error ?? install.status}`);

  await runTests({
    vscodeExecutablePath,
    // An empty extension: duxit itself must come from the installed package.
    extensionDevelopmentPath: path.join(__dirname, "host"),
    extensionTestsPath: path.join(__dirname, `${suite}.js`),
    extensionTestsEnv: { DUXIT_EXTENSIONS_DIR: fs.realpathSync(extensions) },
    launchArgs: [ws, ...profile, "--disable-workspace-trust"],
  });
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
