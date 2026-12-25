// Check a version on npm as a user gets it: all seven packages, `npx` with an
// empty cache, and a local install that finds a planted problem. Usage:
//   node scripts/published.mjs [version] [--wait]     (default: npm's `latest`)
// `--wait`: right after a release, npm can take minutes to serve the launcher.
import assert from "node:assert/strict"
import { spawnSync } from "node:child_process"
import fs from "node:fs"
import os from "node:os"
import path from "node:path"

const work = fs.mkdtempSync(path.join(os.tmpdir(), "duxit-published-"))
const key = `${process.platform}-${process.arch}`

// npm and npx are .cmd files on Windows, which need a shell.
const spawn = (cwd, command, args) =>
  spawnSync(command, args, {
    cwd,
    encoding: "utf8",
    shell: process.platform === "win32",
    env: { ...process.env, npm_config_cache: path.join(work, "cache"), npm_config_prefer_online: "true", npm_config_update_notifier: "false" },
  })
function run(cwd, command, args, status = 0) {
  const r = spawn(cwd, command, args)
  assert.equal(r.status, status, `${command} ${args.join(" ")}: exit ${r.status}\n${r.error ?? ""}${r.stdout}${r.stderr}`)
  return r.stdout.trim()
}
const folder = name => {
  const dir = path.join(work, name)
  fs.mkdirSync(dir)
  return dir
}

try {
  // An exact version only: this value reaches a shell on Windows.
  const asked = (process.argv[2] || "latest").replace(/^v/, "")
  assert.match(asked, /^(latest|\d+\.\d+\.\d+(-[\w.-]+)?)$/, "not a version")
  let tries = process.argv.includes("--wait") ? 20 : 0 // Ten minutes at most.
  const npm = async (...args) => {
    for (; tries > 0 && spawn(work, "npm", args).status !== 0; tries--) {
      console.log(`Waiting for npm ${args.join(" ")}`)
      await new Promise(done => setTimeout(done, 30_000))
    }
    return run(work, "npm", args)
  }
  // npm caches the file, the short metadata (`pack`) and the full metadata
  // (`view`) separately, so wait for each.
  await npm("pack", `@duxit/cli@${asked}`)
  const view = async id => JSON.parse(await npm("view", id, "--json"))
  const main = await view(`@duxit/cli@${asked}`)
  const { version } = main
  const platforms = Object.entries(main.optionalDependencies)
  assert.equal(platforms.length, 6)
  for (const [name, wanted] of platforms) {
    assert.equal(wanted, version, `${name} in the launcher`)
    const p = await view(`${name}@${version}`)
    assert.equal(`${p.os}-${p.cpu}`, name.replace("@duxit/cli-", ""))
    // The unpacked size of a package without its binary is about 1 KB.
    assert.ok(p.dist.unpackedSize > 1_000_000, `${name} has no binary`)
  }

  // Outside any project, with an empty cache: what a first `npx` does.
  assert.equal(run(folder("npx"), "npx", ["--yes", `@duxit/cli@${version}`, "--version"]), `duxit ${version}`)

  const project = folder("project")
  fs.writeFileSync(path.join(project, "package.json"), "{}")
  run(project, "npm", ["install", "--save-dev", "--no-audit", "--no-fund", `@duxit/cli@${version}`])
  assert.deepEqual(fs.readdirSync(path.join(project, "node_modules/@duxit")).sort(), ["cli", `cli-${key}`])
  const duxit = (args, status) => run(project, "npx", ["--offline", "--no-install", "duxit", ...args], status)
  assert.equal(duxit(["--version"]), `duxit ${version}`)
  duxit(["init"])
  fs.writeFileSync(path.join(project, "duxit.json"), '{ "mode": "strict", "plugins": ["@duxit/standard-rules", "@duxit/angular"] }')
  fs.writeFileSync(path.join(project, "ok.html"), "<p>Fine</p>\n")
  duxit(["check"])
  fs.writeFileSync(path.join(project, "bad.html"), '<li *ngFor="let item of items">{{ item }}</li>\n')
  const { problems } = JSON.parse(duxit(["check", "--format", "json"], 1))
  assert.deepEqual(problems.map(p => p.rule), ["duxit/no-legacy-control-flow"])

  console.log(`duxit ${version} from npm works on ${key} (${os.release()}, Node ${process.version}): 7 packages, npx and local install`)
} finally {
  fs.rmSync(work, { recursive: true, force: true })
}
