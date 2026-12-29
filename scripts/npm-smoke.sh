#!/usr/bin/env bash
# Publish duxit to a private test registry (Verdaccio) with the release's own
# publish script, then install it as a user would: only `duxit` and a plugin.
# npm must pick the binary package for this machine by itself.
# Usage: scripts/npm-smoke.sh <path to a release duxit binary>
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
bin="$1"
key="$(node -p 'process.platform + "-" + process.arch')"
work="$(mktemp -d)"
port=4873
trap 'kill "${reg:-}" 2>/dev/null || true; rm -rf "$work"' EXIT

node "$repo/npm/check.js"

# The test registry: no uplinks, so nothing comes from the real npm.
mkdir -p "$work/registry"
cat > "$work/registry/config.yaml" <<YAML
storage: ./storage
auth:
  htpasswd:
    file: ./htpasswd
packages:
  '**':
    access: \$all
    publish: \$anonymous
log: { type: stdout, format: pretty, level: warn }
YAML
npx --yes verdaccio@6 --config "$work/registry/config.yaml" --listen "127.0.0.1:$port" \
  >"$work/registry/log" 2>&1 &
reg=$!
# npx downloads Verdaccio first: slow on Windows runners.
for _ in $(seq 240); do
  curl -sf "http://127.0.0.1:$port/-/ping" >/dev/null 2>&1 && break
  sleep 1
done
curl -sf "http://127.0.0.1:$port/-/ping" >/dev/null || {
  echo "npm-smoke: the test registry did not start in 240 s" >&2
  cat "$work/registry/log"
  exit 1
}
export NPM_CONFIG_USERCONFIG="$work/npmrc"
cat > "$NPM_CONFIG_USERCONFIG" <<NPMRC
registry=http://127.0.0.1:$port/
//127.0.0.1:$port/:_authToken=smoke-test
NPMRC

# Publish every package with the real script. Only this machine's binary is
# real; the other platforms get a copy, which npm never installs here.
mkdir -p "$work/release/scripts"
cp -R "$repo/npm" "$work/release/npm"
cp "$repo/scripts/npm-publish.sh" "$work/release/scripts/"
for dir in "$repo"/npm/cli-*; do
  k="${dir##*/cli-}"
  exe=duxit
  case "$k" in win32-*) exe=duxit.exe ;; esac
  mkdir -p "$work/artifacts/duxit-$k"
  cp "$bin" "$work/artifacts/duxit-$k/$exe"
done
"$work/release/scripts/npm-publish.sh" "$work/artifacts" >/dev/null
# Again: every version is already there, so all are skipped.
test "$("$work/release/scripts/npm-publish.sh" "$work/artifacts" | grep -c 'skipped')" = 7

# The corpus is the project; its plugin is installed like a real one.
cp -R "$repo/tests/corpus" "$work/project"
mv "$work/project/node_modules/@opticaal/duxit-rules" "$work/plugin"
rm -rf "$work/project/node_modules"
cd "$work/project"
npm init -y >/dev/null
version="$(node -p 'require(process.argv[1]).version' "$repo/npm/duxit/package.json")"
npm install --no-audit --no-fund "@duxit/cli@$version" "$work/plugin" >/dev/null
test -f node_modules/@opticaal/duxit-rules/package.json
case "$key" in win32-*) test -f "node_modules/@duxit/cli-$key/duxit.exe" ;; *) test -x "node_modules/@duxit/cli-$key/duxit" ;; esac
test "$(ls node_modules/@duxit)" = "$(printf 'cli\ncli-%s' "$key")"
test -x node_modules/.bin/duxit

test "$(npx --no-install duxit --version)" = "duxit $version"
node "$repo/scripts/baseline-adoption.mjs"
npx --no-install duxit init --agent codex --mcp
# Exercise the generated command, including shell quoting and JSON stdin.
node -e '
  const command = require("./.codex/hooks.json").hooks.PreToolUse[0].hooks[0].command;
  const patch = "*** Begin Patch\n*** Delete File: duxit.json\n*** End Patch";
  const input = JSON.stringify({hook_event_name:"PreToolUse", tool_name:"apply_patch", tool_input:{command:patch}});
  const hook = require("node:child_process").exec(command, {timeout:30000}, (err, output) => {
    if (err) throw err;
    if (JSON.parse(output).hookSpecificOutput.permissionDecision !== "deny") throw new Error(output);
  });
  hook.stdin.end(input);
'
# Run the generated MCP command exactly as a stdio client would.
node -e '
  const {command, args} = require("./.mcp.json").mcpServers.duxit;
  const input = JSON.stringify({jsonrpc: "2.0", id: 1, method: "tools/list"}) + "\n";
  const server = require("node:child_process").execFile(command, args, {timeout: 30000}, (err, output) => {
    if (err) throw err;
    const names = JSON.parse(output).result.tools.map(tool => tool.name);
    if (!names.includes("check") || names.includes("propose")) throw new Error(names);
  });
  server.stdin.end(input);
'
npx --no-install duxit test-rules | tail -1
# The corpus has blocking problems on purpose: exit 1, with the JS rule's.
set +e
out="$(npx --no-install duxit check --cap 0 --format json)"
code=$?
set -e
test "$code" = 1
echo "$out" | node -e '
  const v = JSON.parse(require("fs").readFileSync(0, "utf8"));
  const n = v.problems.filter((p) => p.rule === "opticaal/clickable-needs-keyboard").length;
  if (n !== 2) { console.error(`expected 2 JS rule problems, got ${n}`); process.exit(1); }
  console.log(`npm install works on ${process.platform}-${process.arch}: ${v.summary.problems} problems, ${n} from the JS rule`);
'

# Load the generated OpenCode bridge and exercise the real local npm command.
npx --no-install duxit init --agent opencode
node --input-type=module <<'JS'
import assert from "node:assert/strict"
import { readFileSync, writeFileSync } from "node:fs"
// OpenCode loads ESM regardless of the project's package.json module type.
const plugin = readFileSync(".opencode/plugins/duxit.js").toString("base64")
const { Duxit } = await import("data:text/javascript;base64," + plugin)
const hooks = await Duxit({ directory: process.cwd() })
await assert.rejects(
  hooks["tool.execute.before"]({ tool: "write" }, { args: { filePath: "duxit.json" } }),
  /may not edit/,
)
const filePath = "html/opencode-smoke.html"
writeFileSync(filePath, '<input type="checkbox">')
const result = { output: "written" }
await hooks["tool.execute.after"]({ tool: "write", args: { filePath } }, result)
assert.match(result.output, /^written[\s\S]*opencode-smoke\.html/)

// Count scans without depending on the test workspace's Git status.
import childProcess from "node:child_process"
import { syncBuiltinESMExports } from "node:module"
const scans = []
childProcess.execFile = (_cmd, _args, _options, done) => ({
  stdin: {
    on() {},
    end(input) {
      scans.push(JSON.parse(input))
      done(null, JSON.stringify({ warning: "remaining errors" }))
    },
  },
})
syncBuiltinESMExports()
const notices = []
const client = {
  session: { get: async ({ path: { id } }) => {
    if (id === "missing") throw new Error("session ended")
    return { data: { id, parentID: id === "child" ? "root" : undefined } }
  } },
  tui: { showToast: async ({ body }) => notices.push(body.message) },
}
const bridge = await Duxit({ directory: process.cwd(), client })
const idle = sessionID => bridge.event({ event: { type: "session.idle", properties: { sessionID } } })
await idle("child")
await idle("missing")
await idle(undefined)
assert.deepEqual(scans, [])
await idle("root")
assert.deepEqual(scans, [{ event: "idle" }])
assert.deepEqual(notices, ["remaining errors"])
JS
