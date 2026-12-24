// Checks duxit.vsix as a store would show it. Run `npm run package` first.
"use strict";
const assert = require("node:assert");
const fs = require("node:fs");
const path = require("node:path");
const yauzl = require("yauzl");

const vsix = path.join(__dirname, "../duxit.vsix");
const files = new Map();
yauzl.open(vsix, { lazyEntries: true }, (error, zip) => {
  if (error) throw error;
  zip.on("entry", (entry) => {
    if (entry.fileName.endsWith("/")) return zip.readEntry();
    zip.openReadStream(entry, (e, stream) => {
      if (e) throw e;
      const chunks = [];
      stream.on("data", (c) => chunks.push(c)).on("end", () => {
        files.set(entry.fileName, Buffer.concat(chunks));
        zip.readEntry();
      });
    });
  });
  zip.on("end", check);
  zip.readEntry();
});

function check() {
  const text = (name) => {
    const found = [...files.keys()].find((f) => f.toLowerCase() === `extension/${name}`);
    assert.ok(found, `${name} is missing`);
    return files.get(found).toString("utf8");
  };
  const p = JSON.parse(text("package.json"));
  // A package made before the last change would pass the checks below.
  assert.deepStrictEqual(p, JSON.parse(fs.readFileSync(path.join(__dirname, "../package.json"), "utf8")), "run npm run package again");
  for (const field of ["displayName", "description", "publisher", "license", "icon", "homepage", "bugs", "repository", "keywords"]) {
    assert.ok(p[field], `package.json has no ${field}`);
  }
  assert.match(p.version, /^\d+\.\d+\.\d+$/, "the Marketplace takes no prerelease suffix");

  const icon = files.get(`extension/${p.icon}`);
  assert.ok(icon, "the icon is missing");
  assert.strictEqual(icon.toString("latin1", 1, 4), "PNG");
  assert.ok(icon.readUInt32BE(16) >= 128 && icon.readUInt32BE(20) >= 128, "the icon is smaller than 128 x 128");

  // Relative links and http or SVG images break or are refused in a store.
  for (const [, target] of text("readme.md").matchAll(/\]\(([^)]+)\)/g)) {
    assert.match(target, /^https:\/\/(?!.*\.svg$)/, `README link: ${target}`);
  }
  text("license.txt");
  const own = [...files.keys()].filter((f) => f.startsWith("extension/") && !f.startsWith("extension/node_modules/"));
  assert.deepStrictEqual(own.map((f) => f.toLowerCase()).sort(), ["extension.js", "icon.png", "license.txt", "package.json", "readme.md"].map((f) => `extension/${f}`), "unexpected files");
  assert.ok(files.has("extension/node_modules/vscode-languageclient/package.json"), "the language client is missing");
  console.log(`duxit.vsix ${p.version}: ${files.size} files, ready for a store`);
}
