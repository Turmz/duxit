// Run from the repository root. Only the staged site goes into the Pages artifact.
import { createHash } from "node:crypto";
import assert from "node:assert/strict";
import { cpSync, mkdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { setTimeout as delay } from "node:timers/promises";

const site = process.argv[2];
if (!site) throw new Error("Usage: node scripts/pages.mjs <new-directory> | --verify-live");
const live = site === "--verify-live";

if (!live) {
  mkdirSync(site);
  cpSync("docs", site, { recursive: true });
  for (const asset of ["index.html", "favicon.ico", "apple-touch-icon.png", "social-preview.jpg", "terminal.svg"]) {
    assert(statSync(join(site, asset)).size > 0, "Empty site asset: " + asset);
  }
  // Change the stylesheet URL when its content changes, keeping old URLs valid.
  const css = readFileSync(join(site, "site.css"));
  const version = createHash("sha256").update(css).digest("hex").slice(0, 12);
  const filename = `site.css?v=${version}`;
  const index = join(site, "index.html");
  const html = readFileSync(index, "utf8");
  assert(html.includes('href="site.css"'), "Missing site.css link");
  writeFileSync(index, html.replace('href="site.css"', `href="${filename}"`));
  mkdirSync(join(site, "schema"));
}

for (const [source, filename] of [["config.v0.json", "v0.json"], ["rule.v0.json", "rule.v0.json"]]) {
  const path = join("crates/duxit-core/schema", source);
  const schema = JSON.parse(readFileSync(path, "utf8"));
  const url = "https://duxit.dev/schema/" + filename;
  assert.equal(schema.$id, url, path + " must identify its public URL");
  if (live) {
    await verify(url, schema);
  } else {
    cpSync(path, join(site, "schema", filename));
  }
  console.log(url);
}

// Pages can briefly serve the previous deployment.
async function verify(url, expected) {
  for (let attempt = 1; ; attempt++) {
    try {
      const response = await fetch(url, { signal: AbortSignal.timeout(10000), cache: "no-cache" });
      assert.equal(response.status, 200, url);
      assert.match(response.headers.get("content-type") ?? "", /^application\/json(?:;|$)/i, url);
      assert.deepEqual(await response.json(), expected, url);
      return;
    } catch (error) {
      if (attempt === 6) throw error;
      console.warn(url, error.message, "Retrying in 10 seconds");
      await delay(10000);
    }
  }
}
