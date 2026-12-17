// Every npm package has the Cargo workspace version, and the launcher
// depends on exactly that version of each binary package. With a tag
// (`node npm/check.js v0.1.0`), the tag must name that version too.
"use strict";
const fs = require("node:fs");
const path = require("node:path");
const root = path.join(__dirname, "..");
const cargo = fs.readFileSync(path.join(root, "Cargo.toml"), "utf8");
const version = /\[workspace\.package\][^[]*?\nversion = "([^"]+)"/.exec(cargo)[1];
const read = (dir) => JSON.parse(fs.readFileSync(path.join(__dirname, dir, "package.json"), "utf8"));
const errors = [];
const main = read("duxit");
const dirs = fs.readdirSync(__dirname).filter((d) => d.startsWith("cli-"));
if (main.version !== version) errors.push(`duxit is ${main.version}, Cargo is ${version}`);
for (const d of dirs) {
  const p = read(d);
  if (p.version !== version) errors.push(`${p.name} is ${p.version}, Cargo is ${version}`);
  if (main.optionalDependencies[p.name] !== version) errors.push(`duxit needs ${p.name}@${version}`);
}
if (Object.keys(main.optionalDependencies).length !== dirs.length) errors.push("optionalDependencies and npm/cli-* differ");
const tag = process.argv[2];
if (tag && tag !== `v${version}`) errors.push(`tag ${tag} is not v${version}`);
if (errors.length) {
  console.error(errors.join("\n"));
  process.exit(1);
}
console.log(`npm packages: ${version}, ${dirs.length} platforms`);
