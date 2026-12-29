// The plugin in a real ESLint, compared with the CLI. Needs a release or debug
// binary: DUXIT=<path> npm test (default: ../../target/release/duxit).
"use strict";
const assert = require("node:assert/strict");
const { spawnSync } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { after, before, test } = require("node:test");
const { ESLint } = require("eslint");

const exe = process.platform === "win32" ? "duxit.exe" : "duxit";
const bin = path.resolve(process.env.DUXIT ?? path.join(__dirname, "../../../target/release", exe));
const plugin = path.join(__dirname, "..");
let root;

const write = (rel, text) => {
  fs.mkdirSync(path.dirname(path.join(root, rel)), { recursive: true });
  fs.writeFileSync(path.join(root, rel), text);
};

const FILES = {
  "duxit.json": '{ "mode": "strict", "plugins": ["@duxit/no-px", "@duxit/angular", "@duxit/standard-rules"], "ignore": ["gen/**"] }',
  "src/list.html": '<p>Ærlig 😀</p><li *ngFor="let a of b">😀</li>\n<input style="font-size: 14px">\n',
  "src/list.scss": ".a { padding: 24px 16px; }\n",
  "src/old.html": '<li *ngFor="let a of b"></li>\n',
  "src/clean.css": ".a { color: red; }\n",
  "src/page.js": 'import { trigger } from "@angular/animations";\nvar unused = trigger;\nexport const names = (list) => list.join(", ");\n',
  "gen/a.scss": ".a { padding: 24px; }\n",
};

before(() => {
  root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "duxit-eslint-")));
  for (const [rel, text] of Object.entries(FILES)) write(rel, text);
  // As npm installs them.
  const key = `${process.platform}-${process.arch}`;
  write("node_modules/@duxit/cli/package.json", '{"name":"@duxit/cli","version":"0.0.0"}');
  write(`node_modules/@duxit/cli-${key}/package.json`, `{"name":"@duxit/cli-${key}","version":"0.0.0"}`);
  fs.copyFileSync(bin, path.join(root, `node_modules/@duxit/cli-${key}`, exe));
  fs.chmodSync(path.join(root, `node_modules/@duxit/cli-${key}`, exe), 0o755);
  for (const file of ["index.js", "package.json"]) write(`node_modules/@duxit/eslint-plugin/${file}`, fs.readFileSync(path.join(plugin, file), "utf8"));
});
after(() => fs.rmSync(root, { recursive: true, force: true }));

const eslint = (options = {}) => {
  const duxit = require(path.join(root, "node_modules/@duxit/eslint-plugin"));
  return new ESLint({
    cwd: root,
    overrideConfigFile: true,
    overrideConfig: [
      { files: ["**/*.js"], plugins: { duxit }, processor: "duxit/check", rules: { "no-var": "error" } },
      { files: ["**/*.{html,css,scss}"], plugins: { duxit }, processor: "duxit/only" },
    ],
    ...options,
  });
};
const cli = () => {
  const out = spawnSync(bin, ["check", "--cap", "0", "--format", "json"], { cwd: root, encoding: "utf8" });
  // The CLI counts characters in a line. ESLint counts UTF-16 units: 😀 is two.
  const column = (p) => {
    const line = fs.readFileSync(path.join(root, p.path), "utf8").split("\n")[p.line - 1];
    return [...line].slice(0, p.column - 1).join("").length + 1;
  };
  return JSON.parse(out.stdout).problems.map((p) => `${p.path}:${p.line}:${column(p)} ${p.severity} ${p.rule}`).sort();
};
const own = (m) => m.ruleId !== "no-var";
const lines = (results) =>
  results
    .flatMap((r) =>
      r.messages
        .filter(own)
        .map((m) => `${path.relative(root, r.filePath).replaceAll("\\", "/")}:${m.line}:${m.column} ${m.severity === 2 ? "error" : "warning"} ${m.ruleId}`),
    )
    .sort();

test("ESLint shows exactly the CLI's findings", async () => {
  const expected = cli();
  assert.ok(expected.length >= 6, expected.join("\n"));
  for (const rule of ["no-px", "no-legacy-control-flow", "min-input-font-size", "no-legacy-animations"]) {
    assert.ok(expected.some((l) => l.includes(rule)), `the project has a ${rule} problem`);
  }
  assert.deepEqual(lines(await eslint().lintFiles(["."])), expected);
});

test("a baseline counts in both", async () => {
  write("src/new.html", FILES["src/old.html"]);
  fs.rmSync(path.join(root, "src/new.html"));
  assert.equal(spawnSync(bin, ["baseline"], { cwd: root }).status, 0);
  write("src/new.html", FILES["src/old.html"]);
  try {
    const expected = cli();
    assert.equal(expected.filter((l) => l.includes(" error ")).length, 1, expected.join("\n"));
    assert.deepEqual(lines(await eslint().lintFiles(["."])), expected);
  } finally {
    fs.rmSync(path.join(root, "src/new.html"));
    fs.rmSync(path.join(root, ".duxit/baseline.json"));
  }
});

test("ESLint's own rules and fixes still work", async () => {
  const [result] = await eslint({ fix: true }).lintFiles(["src/page.js"]);
  assert.match(result.output, /let unused|const unused/);
  assert.ok(result.messages.some((m) => m.ruleId === "duxit/no-legacy-animations"));
});

test("unsaved text is checked, and the file is not", async () => {
  const [result] = await eslint().lintText(".b { margin: 8px; }\n\n.c { gap: 8px; }\n", { filePath: "src/clean.css" });
  assert.deepEqual(result.messages.map((m) => [m.line, m.ruleId]), [[1, "duxit/no-px"], [3, "duxit/no-px"]]);
});

test("a broken project is an error, not a clean file", async () => {
  write("duxit.json", "{");
  try {
    const [result] = await eslint().lintFiles(["src/clean.css"]);
    assert.equal(result.errorCount, 1);
    assert.match(result.messages[0].message, /cannot load/);
  } finally {
    write("duxit.json", FILES["duxit.json"]);
  }
});

test("a file that Duxit cannot check is an error", async () => {
  const check = async (filePath, text = ".a { padding: 24px; }\n") => {
    const duxit = require(path.join(root, "node_modules/@duxit/eslint-plugin"));
    const config = { files: ["**/*.{css,less}"], plugins: { duxit }, processor: "duxit/only" };
    const [result] = await eslint({ overrideConfig: [config] }).lintText(text, { filePath });
    return result.messages.map((m) => m.message).join("\n");
  };
  assert.match(await check("src/a.css"), /uses px/);
  assert.match(await check("src/a.less"), /does not check \.less files/);
  assert.match(await check("src/new/a.css"), /folder does not exist/);
  fs.renameSync(path.join(root, "duxit.json"), path.join(root, "off.json"));
  try {
    assert.match(await check("src/a.css"), /no duxit\.json found/);
  } finally {
    fs.renameSync(path.join(root, "off.json"), path.join(root, "duxit.json"));
  }
  // A code block in a Markdown file, as `@eslint/markdown` names it.
  write("README.md", "# Demo\n");
  assert.equal(await check("README.md/0_0.css"), "");
  assert.equal(await check("not-saved.md/0_0.css"), "");
  assert.match(await check("not-saved/0_0.css"), /folder does not exist/);
});
