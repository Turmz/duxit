// Run from a project with @duxit/cli installed. Only the temporary copy
// gets a config, a baseline and edits. No agent or GitHub login is needed.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const launcher = resolve("node_modules/@duxit/cli/bin/duxit.js");
const root = mkdtempSync(join(tmpdir(), "duxit-adoption-"));
const file = "cart.scss";
const old = ".cart { padding: 8px; }\n";

function run(args, expected = 0, event) {
  const result = spawnSync(process.execPath, [launcher, ...args], {
    cwd: root,
    env: { ...process.env, GITHUB_WORKSPACE: root },
    encoding: "utf8",
    input: event && JSON.stringify(event),
    timeout: 30_000,
  });
  if (result.error) throw result.error;
  assert.equal(result.status, expected, `${args.join(" ")}\n${result.stderr}\n${result.stdout}`);
  return result.stdout;
}

function check(exit) {
  const report = JSON.parse(run(["check", "--format", "json"], exit));
  assert.equal(report.phase, "ci");
  return report;
}

try {
  const source = join(root, file);
  const config = join(root, "duxit.json");
  writeFileSync(source, old);
  run(["init"]);
  const created = JSON.parse(readFileSync(config, "utf8"));
  writeFileSync(config, JSON.stringify({ ...created, plugins: [...created.plugins, "@duxit/no-px"] }));
  const initial = check(0);
  assert.equal(initial.mode, "advisory");
  assert.equal(initial.summary.problems, 1);
  assert.equal(initial.problems[0].severity, "warning");
  assert.equal(initial.problems[0].baselined, false);

  run(["baseline"]);
  const settings = JSON.parse(readFileSync(config, "utf8"));
  writeFileSync(config, JSON.stringify({ ...settings, mode: "strict" }));
  assert.equal(check(0).summary.baselined, 1);

  // The existing issue moves down a line in the very file being edited.
  writeFileSync(source, ".total { margin: 4px; }\n" + old);
  const edit = JSON.parse(run(["hook", "codex"], 0, {
    cwd: root,
    hook_event_name: "PostToolUse",
    tool_name: "apply_patch",
    tool_input: { command: `*** Begin Patch\n*** Update File: ${file}\n*** End Patch` },
  }));
  assert.equal(edit.hookSpecificOutput.permissionDecision, undefined);
  assert.match(edit.hookSpecificOutput.additionalContext, /cart\.scss:1:\d+\s+error\s+duxit\/no-px/);
  assert.match(edit.hookSpecificOutput.additionalContext, /cart\.scss:2:\d+\s+warning \(baseline\)/);

  const strict = check(1);
  assert.equal(strict.mode, "strict");
  assert.equal(strict.summary.blocking, 1);
  assert.deepEqual(strict.problems.map(p => [p.line, p.severity, p.baselined, p.blocking]), [
    [1, "error", false, true],
    [2, "warning", true, false],
  ]);
  const annotations = run(["check", "--format", "github"], 1);
  assert.match(annotations, /^::error file=cart\.scss,line=1,.*title=duxit\/no-px::/m);
  assert.match(annotations, /^::warning file=cart\.scss,line=2,.*title=duxit\/no-px::/m);

  writeFileSync(source, ".total { margin: 0.25rem; }\n" + old);
  const fixed = check(0);
  assert.equal(fixed.summary.problems, 1);
  assert.equal(fixed.summary.baselined, 1);
  console.log("Baseline adoption passed. Only the new error blocked strict CI.");
} finally {
  rmSync(root, { recursive: true, force: true });
}
