// Checks duxit.vsix as a store would show it. `npm run check-package` makes it first.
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
  for (const field of ["displayName", "description", "publisher", "license", "icon", "homepage", "bugs", "repository", "keywords"]) {
    assert.ok(p[field], `package.json has no ${field}`);
  }
  // Exact case: a store installs on systems where `Extension.js` is another file.
  assert.ok(files.has(path.posix.join("extension", p.main)), `${p.main} is missing`);
  assert.match(p.version, /^\d+\.\d+\.\d+$/, "the Marketplace takes no prerelease suffix");

  const icon = files.get(`extension/${p.icon}`);
  assert.ok(icon, "the icon is missing");
  assert.strictEqual(icon.toString("latin1", 1, 4), "PNG");
  assert.ok(icon.readUInt32BE(16) >= 128 && icon.readUInt32BE(20) >= 128, "the icon is smaller than 128 x 128");

  // http and SVG images are refused in a store, and vsce gives relative links
  // a wrong address. The packaged README hides that: read the source.
  const readme = fs.readFileSync(path.join(__dirname, "../README.md"), "utf8");
  for (const [, target] of readme.matchAll(/\]\(([^)]+)\)/g)) {
    assert.match(target, /^https:\/\/(?!.*\.svg$)/, `README link: ${target}`);
  }
  text("readme.md");
  text("license.txt");
  const own = [...files.keys()].filter((f) => f.startsWith("extension/") && !f.startsWith("extension/node_modules/"));
  assert.deepStrictEqual(own.map((f) => f.toLowerCase()).sort(), ["extension.js", "icon.png", "license.txt", "package.json", "readme.md"].map((f) => `extension/${f}`), "unexpected files");
  assert.ok(files.has("extension/node_modules/vscode-languageclient/package.json"), "the language client is missing");
  console.log(`duxit.vsix ${p.version}: ${files.size} files, ready for a store`);
}
