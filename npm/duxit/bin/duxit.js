#!/usr/bin/env node
// Runs the duxit binary from the package for this OS and CPU (installed as
// an optional dependency, like Biome and esbuild do).
"use strict";
const { spawnSync } = require("node:child_process");
const fs = require("node:fs");

const key = `${process.platform}-${process.arch}`;
const supported = [
  "linux-x64",
  "linux-arm64",
  "darwin-x64",
  "darwin-arm64",
  "win32-x64",
  "win32-arm64",
];
if (!supported.includes(key)) {
  console.error(`duxit: no binary for ${key} yet (supported: ${supported.join(", ")})`);
  process.exit(2);
}
const pkg = `@duxit/cli-${key}`;
let bin;
try {
  const exe = process.platform === "win32" ? "duxit.exe" : "duxit";
  bin = require.resolve(`${pkg}/${exe}`);
} catch {
  console.error(
    `duxit: ${pkg} is not installed. Install @duxit/cli again without --omit=optional or --no-optional.`,
  );
  process.exit(2);
}
try {
  fs.accessSync(bin, fs.constants.X_OK);
} catch {
  try {
    fs.chmodSync(bin, 0o755);
  } catch {}
}
const r = spawnSync(bin, process.argv.slice(2), { stdio: "inherit" });
if (r.error) {
  console.error(`duxit: ${r.error.message}`);
  process.exit(2);
}
if (r.signal) {
  // Like a shell: 128 + the signal number, so a killed run never looks like
  // "problems found" (1).
  console.error(`duxit: killed by ${r.signal}`);
  const n = require("node:os").constants.signals[r.signal];
  process.exit(n ? 128 + n : 2);
}
process.exit(r.status ?? 2);
