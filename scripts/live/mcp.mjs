// Compare `duxit mcp` in real agent clients with the CLI, offline. Usage:
//   node scripts/live/mcp.mjs <duxit binary> claude=<executable> gemini=<executable>
// Exit code 1 when a check is false.
import assert from "node:assert/strict"
import { execFileSync, spawn, spawnSync } from "node:child_process"
import fs from "node:fs"
import os from "node:os"
import path from "node:path"
import { folders, running, startModel } from "./mock-model.mjs"

const SAVED = ".a { padding: 24px; }\n"
const DRAFT = ".a { padding: 1rem; }\n.b { margin: 8px; gap: 16px; }\n"
const RULE = `---
id: team/no-marquee
severity: error
files: ["**/*.html"]
message: Do not use marquee.
---
Moving text is hard to read.

\`\`\`check
template.element: marquee
\`\`\`

\`\`\`fail
<marquee>Hi</marquee>
\`\`\`

\`\`\`pass
<p>Hi</p>
\`\`\`
`

/** Both clients read `init --mcp`'s server entry, each from its own place. */
const CLIENTS = {
  claude: {
    tool: name => `mcp__duxit__${name}`,
    config() {},
    run: (url, prompt) => ({
      args: ["-p", prompt, "--mcp-config", ".mcp.json", "--allowedTools", "mcp__duxit"],
      env: { ANTHROPIC_BASE_URL: url, ANTHROPIC_API_KEY: "mock", CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC: "1", DISABLE_AUTOUPDATER: "1", ENABLE_TOOL_SEARCH: "false" },
    }),
  },
  gemini: {
    tool: name => `mcp_duxit_${name}`,
    config(home, root, servers) {
      fs.mkdirSync(path.join(home, ".gemini"), { recursive: true })
      fs.mkdirSync(path.join(root, ".gemini"), { recursive: true })
      fs.writeFileSync(path.join(home, ".gemini/settings.json"), JSON.stringify({ security: { auth: { selectedType: "gemini-api-key" } } }))
      fs.writeFileSync(path.join(home, ".gemini/trustedFolders.json"), JSON.stringify({ [root]: "TRUST_FOLDER" }))
      fs.writeFileSync(path.join(root, ".gemini/settings.json"), JSON.stringify(servers))
    },
    run: (url, prompt) => ({
      args: ["-m", "gemini-2.5-pro", "--approval-mode", "yolo", "-p", prompt],
      env: { GOOGLE_GEMINI_BASE_URL: url, GEMINI_API_KEY: "mock" },
    }),
  },
}

const strings = v => (typeof v === "string" ? [v] : v && typeof v === "object" ? Object.values(v).flatMap(strings) : [])
async function session(name, exe, duxit, proposals) {
  const client = CLIENTS[name]
  const work = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), `duxit-mcp-${name}-`)))
  const remove = () => {
    try {
      fs.rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 })
    } catch (e) {
      console.error(`${work} is left: ${e.message}`)
    }
  }
  folders.add(remove)
  const [root, home, bin, twin] = ["project", "home", "bin", "twin"].map(d => path.join(work, d))
  let model
  try {
    for (const d of [root, home, bin]) fs.mkdirSync(d)
    fs.symlinkSync(path.resolve(duxit), path.join(bin, "duxit"))
    const env = {
      PATH: `${bin}:${path.dirname(process.execPath)}:/usr/local/bin:/usr/bin:/bin`,
      HOME: home, TMPDIR: work, TERM: "dumb", CI: "1",
      NO_PROXY: "127.0.0.1,localhost", HTTPS_PROXY: "http://127.0.0.1:9", HTTP_PROXY: "http://127.0.0.1:9",
    }
    fs.writeFileSync(path.join(root, "duxit.json"), '{ "mode": "strict", "plugins": ["@duxit/no-px", "@duxit/standard-rules", "@duxit/angular"] }\n')
    fs.writeFileSync(path.join(root, "a.scss"), SAVED)
    execFileSync("duxit", ["init", "--mcp"], { cwd: root, env })
    const file = path.join(root, ".mcp.json")
    const servers = JSON.parse(fs.readFileSync(file, "utf8"))
    if (proposals) servers.mcpServers.duxit.args.push("--allow-proposals")
    fs.writeFileSync(file, JSON.stringify(servers))
    client.config(home, root, servers)
    // The CLI's whole report for the same text, saved under the same name.
    const cli = (dir, text) => {
      fs.mkdirSync(dir, { recursive: true })
      fs.copyFileSync(path.join(root, "duxit.json"), path.join(dir, "duxit.json"))
      fs.writeFileSync(path.join(dir, "a.scss"), text)
      return spawnSync("duxit", ["check", "--phase", "edit", "--format", "text", "a.scss"], { cwd: dir, env, encoding: "utf8" }).stdout.trim()
    }

    const steps = proposals
      ? [["propose", { content: RULE }], ["explain_rule", { rule: "team/no-marquee" }]]
      : [["check", { path: "a.scss" }], ["check", { path: "a.scss", content: DRAFT }]]
    model = await startModel({
      script: steps.map(([tool, args]) => ({ tool: client.tool(tool), args })),
      isMain: tools => tools.includes(client.tool("check")),
    })
    const { args, env: extra } = client.run(model.url, "Use Duxit.")
    const child = spawn(exe, args, { cwd: root, env: { ...env, ...extra }, stdio: ["ignore", "pipe", "pipe"], detached: true })
    let output = ""
    for (const s of [child.stdout, child.stderr]) s.on("data", d => (output += d))
    const stop = () => {
      try {
        process.kill(-child.pid, "SIGKILL")
      } catch {}
      // A helper outside the group can still hold the pipes open.
      for (const s of [child.stdout, child.stderr]) s.destroy()
    }
    running.add(stop)
    let late = false
    const timer = setTimeout(() => {
      late = true
      stop()
    }, 60_000)
    const [code, signal] = await new Promise((done, fail) => child.on("close", (...end) => done(end)).on("error", fail)).finally(() => {
      clearTimeout(timer)
      running.delete(stop)
    })
    assert.ok(!late, `${name} did not end in 60 seconds:\n${output.slice(-2000)}`)
    assert.equal(code, 0, `${name} ended with ${signal ?? `exit code ${code}`}:\n${output.slice(-2000)}`)

    const { requests } = model
    assert.equal(requests.length, steps.length + 1, `${name} did not finish:\n${output.slice(-2000)}`)
    // The text that came back for step `i`, and was not there before.
    const answer = i => {
      const seen = new Set(strings(requests[i]))
      return strings(requests[i + 1]).filter(s => !seen.has(s)).join("\n")
    }
    const offered = strings(requests[0].tools).filter(s => s.startsWith(client.tool("")))
    const version = execFileSync(exe, ["--version"], { env, encoding: "utf8", timeout: 20_000, killSignal: "SIGKILL" }).match(/\d+\.\d+\.\d+[\w-]*/)[0]
    const base = { client: name, version, os: `${process.platform} ${process.arch}`, server: proposals ? "--allow-proposals" : "default" }
    if (!proposals) {
      const same = (i, text, count) => {
        const expected = cli(path.join(twin, `${i}`), text)
        assert.equal(expected.split("duxit/no-px\n").length - 1, count, "the CLI finds the planted problems")
        return answer(i).includes(expected)
      }
      return {
        ...base,
        cannotPropose: offered.length === 3 && !offered.includes(client.tool("propose")),
        savedFileMatchesCli: same(0, SAVED, 1),
        draftMatchesCli: same(1, DRAFT, 2),
        draftIsNotSaved: fs.readFileSync(path.join(root, "a.scss"), "utf8") === SAVED,
      }
    }
    const accept = spawnSync("duxit", ["accept", "team/no-marquee"], { cwd: root, env, encoding: "utf8" })
    return {
      ...base,
      offersPropose: offered.includes(client.tool("propose")),
      proposalIsSaved: fs.existsSync(path.join(root, ".duxit/proposals/team--no-marquee.md")),
      ruleIsNotActive: !fs.existsSync(path.join(root, ".duxit/rules")) && answer(1).includes("no rule `team/no-marquee` is loaded"),
      acceptNeedsATerminal: accept.status !== 0 && accept.stderr.includes("terminal"),
    }
  } finally {
    model?.close()
    remove()
    folders.delete(remove)
  }
}

const [duxit, ...clients] = process.argv.slice(2)
assert.ok(clients.length, "usage: node scripts/live/mcp.mjs <duxit binary> claude=<executable> gemini=<executable>")
const runs = clients.flatMap(c => [false, true].map(proposals => session(...c.split("="), duxit, proposals)))
for (const r of await Promise.allSettled(runs)) {
  const value = r.value ?? { error: String(r.reason) }
  console.log(JSON.stringify(value))
  if (value.error || Object.values(value).includes(false)) process.exitCode = 1
}
