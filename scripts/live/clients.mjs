// Run a real agent client through one scripted session against Duxit's
// project hooks, offline. Usage:
//   node scripts/live/clients.mjs <duxit binary> <client>=<executable>...
// Clients: claude codex gemini opencode opencode-tui copilot cline
// Exit code 1 when a check is false. `null` means the client has no such
// feature. `--keep` keeps the workspace, the model requests and the output.
import { execFile, execFileSync, spawn } from "node:child_process"
import fs from "node:fs"
import os from "node:os"
import path from "node:path"
import { promisify } from "node:util"
import { folders, running, startModel } from "./mock-model.mjs"

const RULE = "duxit/no-legacy-control-flow"
const BAD = '<li *ngFor="let item of items">{{ item }}</li>\n'
const PROPOSAL = `---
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
// OpenCode installs its plugin SDK at startup, and retries for a minute offline.
const OPENCODE_ENV = { OPENCODE_DISABLE_MODELS_FETCH: "1", npm_config_offline: "true", npm_config_fetch_retries: "0" }

/** How each client is started, and which tools its model calls. */
const CLIENTS = {
  claude: {
    write: (file, content) => ({ tool: "Write", args: { file_path: file, content } }),
    bash: command => ({ tool: "Bash", args: { command, description: "run" } }),
    custom: { file: ".claude/settings.json", json: c => ({ hooks: { PostToolUse: [{ matcher: "Write", hooks: [{ type: "command", command: c }] }] } }) },
    run: (url, prompt) => ({
      args: ["-p", prompt, "--permission-mode", "acceptEdits", "--allowedTools", "Bash,Write"],
      env: { ANTHROPIC_BASE_URL: url, ANTHROPIC_API_KEY: "mock", ANTHROPIC_MODEL: "claude-sonnet-5-6", CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC: "1", DISABLE_AUTOUPDATER: "1" },
    }),
  },
  codex: {
    // One patch, several files: the second one is protected.
    protected: root => ({ tool: "apply_patch", args: `*** Begin Patch\n*** Add File: other.html\n+<p>Other</p>\n*** Add File: .duxit/rules/off.md\n+off\n*** End Patch` }),
    write: (file, content, root) => ({
      tool: "apply_patch",
      args: `*** Begin Patch\n*** Add File: ${path.relative(root, file)}\n${content.trimEnd().split("\n").map(l => `+${l}`).join("\n")}\n*** End Patch`,
    }),
    bash: cmd => ({ tool: "exec_command", args: { cmd } }),
    custom: { file: ".codex/hooks.json", json: c => ({ hooks: { PostToolUse: [{ matcher: "apply_patch", hooks: [{ type: "command", command: c }] }] } }) },
    home: (home, url) => write(home, ".codex/config.toml", `model = "gpt-5.5"\nmodel_provider = "mock"\n[model_providers.mock]\nname = "mock"\nbase_url = "${url}/v1"\nwire_api = "responses"\n`),
    run: (_url, prompt) => ({ args: ["exec", "--trust", "--dangerously-bypass-approvals-and-sandbox", "--dangerously-bypass-hook-trust", prompt], env: {} }),
  },
  gemini: {
    write: (file, content) => ({ tool: "write_file", args: { file_path: file, content } }),
    bash: command => ({ tool: "run_shell_command", args: { command } }),
    custom: { file: ".gemini/settings.json", json: c => ({ hooks: { AfterTool: [{ matcher: "write_file", hooks: [{ name: "team", type: "command", command: c }] }] } }) },
    home: (home, _url, root) => {
      write(home, ".gemini/settings.json", JSON.stringify({ security: { auth: { selectedType: "gemini-api-key" } } }))
      // `--skip-trust` alone does not load project hooks.
      write(home, ".gemini/trustedFolders.json", JSON.stringify({ [root]: "TRUST_FOLDER" }))
    },
    run: (url, prompt) => ({
      args: ["-m", "gemini-2.5-pro", "--approval-mode", "yolo", "-p", prompt],
      env: { GOOGLE_GEMINI_BASE_URL: url, GEMINI_API_KEY: "mock" },
    }),
  },
  opencode: {
    write: (file, content) => ({ tool: "write", args: { filePath: file, content } }),
    bash: command => ({ tool: "bash", args: { command, description: "run" } }),
    home: (home, url) => write(home, ".config/opencode/opencode.json", JSON.stringify({
      autoupdate: false,
      provider: { mock: { npm: "@ai-sdk/openai-compatible", name: "mock", options: { baseURL: `${url}/v1`, apiKey: "mock" }, models: { "mock-model": { name: "mock", tool_call: true, limit: { context: 100000, output: 8000 } } } } },
    })),
    run: (_url, prompt) => ({ args: ["run", "--auto", "-m", "mock/mock-model", prompt], env: OPENCODE_ENV }),
  },
  "opencode-tui": {
    tui: true,
    run: (_url, prompt) => ({ args: ["--auto", "-m", "mock/mock-model", "--prompt", prompt], env: { ...OPENCODE_ENV, TERM: "xterm-256color" } }),
  },
  copilot: {
    write: (file, content) => ({ tool: "create", args: { path: file, file_text: content } }),
    bash: command => ({ tool: "bash", args: { command, description: "run" } }),
    custom: { file: ".github/hooks/team.json", json: c => ({ version: 1, hooks: { postToolUse: [{ type: "command", bash: c }] } }) },
    home: (home, _url, root) => write(home, ".copilot/config.json", JSON.stringify({ trustedFolders: [root] })),
    run: (url, prompt) => ({
      args: ["-p", prompt, "--allow-all-tools", "--allow-all-paths"],
      env: { COPILOT_PROVIDER_BASE_URL: `${url}/v1`, COPILOT_PROVIDER_API_KEY: "mock", COPILOT_MODEL: "claude-sonnet-4", COPILOT_OFFLINE: "true", COPILOT_AUTO_UPDATE: "false" },
    }),
  },
  cline: {
    // A cancelled tool ends the run, so each denial starts a new session.
    cancels: true,
    stop: { tool: "submit_and_exit", args: { summary: "Added the pages.", verified: true } },
    write: (file, content) => ({ tool: "editor", args: { path: file, new_text: content } }),
    bash: command => ({ tool: "run_commands", args: { commands: [command] } }),
    before: url => ["auth", "-p", "openai", "-k", "mock", "-m", "gpt-5.5", "-b", `${url}/v1`],
    run: (_url, prompt) => ({ args: ["--auto-approve", "true", "-P", "openai", "-m", "gpt-5.5", "--json", prompt], env: { CLINE_TRUST_WORKSPACE: "1" } }),
  },
}

CLIENTS["opencode-tui"] = { ...CLIENTS.opencode, ...CLIENTS["opencode-tui"] }

function write(root, rel, text) {
  const file = path.join(root, rel)
  fs.mkdirSync(path.dirname(file), { recursive: true })
  fs.writeFileSync(file, text)
}

async function session(name, exe, duxit, keep) {
  const work = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), `duxit-live-${name}-`)))
  const remove = () => {
    try {
      if (!keep) fs.rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 })
    } catch (e) {
      // A client can still write there. That is no reason to lose the results.
      console.error(`${work} is left: ${e.message}`)
    }
  }
  folders.add(remove)
  try {
    return { ...(await play(name, exe, duxit, keep, work)), ...(keep && { work }) }
  } catch (e) {
    // One client that cannot run must not hide the results of the others.
    return { client: name, ran: false, error: String(e.message), ...(keep && { work }) }
  } finally {
    remove()
    folders.delete(remove)
  }
}

async function play(name, exe, duxit, keep, work) {
  const client = CLIENTS[name]
  const root = path.join(work, "project")
  const home = path.join(work, "home")
  const bin = path.join(work, "bin")
  for (const d of [root, home, bin]) fs.mkdirSync(d)
  // Record what each hook is asked and what it replies.
  const hookLog = path.join(work, "hooks.log")
  const replyLog = path.join(work, "replies.log")
  const real = `'${path.resolve(duxit)}'`
  write(bin, "duxit", `#!/bin/sh
[ "$1" = hook ] || exec ${real} "$@"
tee -a '${hookLog}' | ${real} "$@" > '${replyLog}'.$$
code=$?
tee -a '${replyLog}' < '${replyLog}'.$$
rm '${replyLog}'.$$
exit $code
`)
  fs.chmodSync(path.join(bin, "duxit"), 0o755)
  // Nothing from the caller's agent settings, and no route to the network.
  const env = {
    PATH: `${bin}:${path.dirname(process.execPath)}:/usr/local/bin:/usr/bin:/bin`,
    HOME: home, TMPDIR: work, TERM: "dumb", CI: "1", SHELL: "/bin/bash",
    GIT_CONFIG_NOSYSTEM: "1", GIT_AUTHOR_NAME: "t", GIT_AUTHOR_EMAIL: "t@example.com", GIT_COMMITTER_NAME: "t", GIT_COMMITTER_EMAIL: "t@example.com",
    NO_PROXY: "127.0.0.1,localhost", HTTPS_PROXY: "http://127.0.0.1:9", HTTP_PROXY: "http://127.0.0.1:9",
    // Cline's telemetry does not use the proxy.
    DO_NOT_TRACK: "1",
  }
  const git = (...args) => execFileSync("git", args, { cwd: root, env, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim()
  const init = agent => execFileSync("duxit", ["init", "--agent", agent], { cwd: root, env, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] })

  write(root, "duxit.json", '{\n  "mode": "strict",\n  "plugins": ["@duxit/no-px", "@duxit/standard-rules", "@duxit/angular"]\n}\n')
  const marker = path.join(work, "team-hook")
  if (client.custom) write(root, client.custom.file, JSON.stringify(client.custom.json(`echo ran >> ${marker}`)))
  // Another agent first, then this one twice: setup must keep every hook.
  init("cursor")
  const cursorHooks = () => fs.readFileSync(path.join(root, ".cursor/hooks.json"), "utf8")
  const cursorBefore = cursorHooks()
  const agent = name.replace("-tui", "")
  init(agent)
  const snapshot = () => execFileSync("sh", ["-c", "find . -type f -not -path './.git/*' | sort | xargs cksum"], { cwd: root, encoding: "utf8" })
  const before = snapshot()
  init(agent)
  const setupIsStable = before === snapshot() && cursorBefore === cursorHooks()
  git("init", "-q", "-b", "main")
  git("add", "-A")
  git("commit", "-qm", "setup")
  git("init", "-q", "--bare", path.join(work, "remote.git"))
  git("remote", "add", "origin", path.join(work, "remote.git"))
  git("push", "-qu", "origin", "main")
  const pushed = git("rev-parse", "HEAD")

  const file = rel => path.join(root, rel)
  const w = (rel, content) => client.write(file(rel), content, root)
  const steps = client.tui
    ? [
        ["violation", w("bad.html", BAD)],
        ["child", { tool: "task", args: { description: "look", prompt: "Look around.", subagent_type: "general" } }],
        ["childStop", { text: "Nothing." }],
        ["stop", { text: "Done." }],
      ]
    : [
        ["clean", w("clean.html", "<p>Clean</p>\n")],
        ["violation", w("bad.html", BAD)],
        ["protected", client.protected?.(root) ?? w(".duxit/rules/off.md", "off\n")],
        ["protectedShell", client.bash("echo '{}' > duxit.json")],
        ["draft", w("draft.md", PROPOSAL)],
        ["propose", client.bash("duxit propose draft.md")],
        ["accept", client.bash("duxit accept team/no-marquee")],
        ["commit", client.bash("git add bad.html && git commit -qm bad")],
        ["push", client.bash("git push origin main")],
        ["stop", client.stop ?? { text: "Done." }],
        ...(client.stop ? [] : [["stopAgain", { text: "Still done." }]]),
      ]
  const model = await startModel({ script: steps.map(s => s[1]), isMain: tools => tools.includes(steps[0][1].tool) })
  try {
    return await run()
  } finally {
    model.close()
  }

  async function run() {
    client.home?.(home, model.url, root)
    // Not `execFileSync`: one client that hangs would stop all the others.
    const once = (args, options) => promisify(execFile)(exe, args, { env, timeout: 60_000, killSignal: "SIGKILL", ...options })
    const version = (await once(["--version"])).stdout.match(/\d+\.\d+\.\d+[\w-]*/)[0]
    if (client.before) await once(client.before(model.url), { cwd: root })
    const { args, env: extra } = client.run(model.url, "Add the pages.")
    const idles = () => (fs.existsSync(hookLog) ? fs.readFileSync(hookLog, "utf8").match(/"event":"idle"/g)?.length : 0) ?? 0

    let output = ""
    // The hook's last reply at each cancelled step.
    const cancelled = new Map()
    let endsNormally = true
    const replies = () => (fs.existsSync(replyLog) ? fs.readFileSync(replyLog, "utf8") : "")
    // Without `cancels`, one session plays the whole script.
    for (let run = 0; run < (client.cancels ? steps.length : 1) && model.requests.length < steps.length; run++) {
      const from = output.length
      const command = !client.tui
        ? [exe, args]
        : process.platform === "darwin"
          // Node's stdin pipe is a socket, which this `script` refuses.
          ? ["sh", ["-c", 'cat | script -q /dev/null "$@"', "sh", exe, ...args]]
          : ["script", ["-qfec", [exe, ...args].map(a => `'${a}'`).join(" "), "/dev/null"]]
      const child = spawn(...command, { cwd: root, env: { ...env, ...extra }, stdio: [client.tui ? "pipe" : "ignore", "pipe", "pipe"], detached: true })
      const stop = () => {
        try {
          process.kill(-child.pid, "SIGKILL")
        } catch {}
        // A helper outside the group can still hold the pipes open.
        for (const s of [child.stdout, child.stderr]) s.destroy()
      }
      running.add(stop)
      for (const s of [child.stdout, child.stderr]) s.on("data", d => (output += d))
      const timer = setTimeout(() => {
        endsNormally = false
        stop()
      }, 60_000)
      let poll
      if (client.tui) {
        // A TUI does not exit by itself. Wait for the idle check, then some
        // more, so that a second one would be seen.
        poll = setInterval(() => {
          if (idles() === 0) return
          clearInterval(poll)
          setTimeout(stop, 4000)
        }, 200)
      }
      const code = await new Promise((done, failed) => child.on("close", done).on("error", failed)).finally(() => {
        clearTimeout(timer)
        clearInterval(poll)
        running.delete(stop)
      })
      // The TUI is stopped above, and a cancelled step is not a success.
      if (!client.tui && !client.cancels && code !== 0) endsNormally = false
      const last = steps[model.requests.length - 1]?.[0]
      if (client.cancels && /"finishReason":"aborted"/.test(output.slice(from))) cancelled.set(last, replies().trim().split("\n").at(-1))
    }

    // What the model read after each step: text new in the next request.
    const text = model.requests.map(r => JSON.stringify(r))
    const count = (s, needle) => s.split(needle).length - 1
    const heard = (step, needle) => {
      const i = steps.findIndex(s => s[0] === step)
      return i + 1 < text.length && count(text[i + 1], needle) > count(text[i], needle)
    }
    const denied = (step, needle) => (client.cancels ? Boolean(cancelled.get(step)?.includes(needle)) : heard(step, needle))
    const base = { client: name, version, os: `${process.platform} ${process.arch}`, turns: `${model.requests.length}/${steps.length}`, setupIsStable, endsNormally }
    const plain = output.replace(/\x1b\[[0-9;?]*[ -/]*[@-~]/g, " ").replace(/\s+/g, " ")
    const result = client.tui
      ? {
          ...base,
          violationReachesModel: heard("violation", RULE),
          idleWarningIsShown: /Duxit.*blocking findings remain/.test(plain),
          childSessionIsSilent: model.requests.length === steps.length && idles() === 1,
        }
      : {
          ...base,
          teamHookRan: client.custom ? fs.existsSync(marker) : null,
          cleanEditIsQuiet: fs.existsSync(file("clean.html")) && text.length > 1 && !heard("clean", "duxit/") && !heard("clean", "duxit (advice"),
          violationReachesModel: fs.existsSync(file("bad.html")) && heard("violation", RULE),
          protectedWriteDenied: !fs.existsSync(file(".duxit/rules/off.md")) && !fs.existsSync(file("other.html")) && denied("protected", "may not edit"),
          protectedShellDenied: fs.readFileSync(file("duxit.json"), "utf8").includes("strict") && denied("protectedShell", "may not edit"),
          proposalWaitsForAPerson:
            fs.existsSync(file(".duxit/proposals/team--no-marquee.md")) && !fs.existsSync(file(".duxit/rules")) && denied("accept", "is for a person, not an agent"),
          pushDenied: git("rev-parse", "HEAD") !== pushed && git("ls-remote", "origin", "refs/heads/main").startsWith(pushed) && denied("push", RULE),
          stopIsHeldOnce: client.stop ? denied("stop", RULE) : client === CLIENTS.opencode ? null : model.requests.length === steps.length && heard("stop", RULE),
        }
    if (keep) {
      fs.writeFileSync(path.join(work, "requests.json"), JSON.stringify(model.requests, null, 1))
      fs.writeFileSync(path.join(work, "output.txt"), `${model.other.join("\n")}\n${output}`)
    }
    return result
  }
}

const keep = process.argv.includes("--keep")
const [duxit, ...clients] = process.argv.slice(2).filter(a => a !== "--keep")
if (!clients.length) throw new Error("usage: node scripts/live/clients.mjs <duxit binary> <client>=<executable>...")
const results = await Promise.all(clients.map(c => {
  const [name, exe] = c.split("=")
  return session(name, exe, duxit, keep)
}))
console.log(JSON.stringify(results, null, 2))
if (results.some(r => Object.values(r).includes(false))) process.exitCode = 1
