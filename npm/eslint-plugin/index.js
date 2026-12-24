// Shows Duxit's findings in ESLint. There is no rule here: every finding comes
// from the project's own `duxit` binary, through `duxit lsp`, because that
// takes the text ESLint has (which an editor may not have saved yet).
"use strict";
const { spawnSync } = require("node:child_process");
const { createRequire } = require("node:module");
const path = require("node:path");
const { pathToFileURL } = require("node:url");
const { version } = require("./package.json");

let binary;
function duxit() {
  if (binary) return binary;
  // The platform package belongs to @duxit/cli, so look from there.
  const cli = createRequire(require.resolve("@duxit/cli/package.json"));
  const exe = process.platform === "win32" ? "duxit.exe" : "duxit";
  binary = cli.resolve(`@duxit/cli-${process.platform}-${process.arch}/${exe}`);
  return binary;
}

function frame(message) {
  const body = JSON.stringify({ jsonrpc: "2.0", ...message });
  return `Content-Length: ${Buffer.byteLength(body)}\r\n\r\n${body}`;
}

/** The messages in a server's output. */
function* messages(output) {
  for (let at = 0; at < output.length; ) {
    const start = output.indexOf("\r\n\r\n", at) + 4;
    const length = Number(/Content-Length: (\d+)/i.exec(output.toString("latin1", at, start))[1]);
    at = start + length;
    yield JSON.parse(output.toString("utf8", start, at));
  }
}

/** Duxit's findings in `text`, as ESLint messages. */
function check(text, filename) {
  const file = path.resolve(filename);
  const uri = pathToFileURL(file).href;
  // shortcut: one short process per file, keep a server in a worker if a
  // large project finds this slow (docs/eslint.md has the numbers).
  const run = spawnSync(duxit(), ["lsp"], {
    cwd: path.dirname(file),
    maxBuffer: 64 * 1024 * 1024,
    timeout: 60_000,
    input: [
      { id: 1, method: "initialize", params: { capabilities: {} } },
      { method: "initialized", params: {} },
      { method: "textDocument/didOpen", params: { textDocument: { uri, languageId: "", version: 1, text } } },
      { id: 2, method: "shutdown" },
      { method: "exit" },
    ]
      .map(frame)
      .join(""),
  });
  // An unfinished check must not look like a clean file.
  if (run.error || run.status !== 0) {
    throw new Error(`duxit could not check ${filename}: ${run.error?.message ?? `exit ${run.status}\n${run.stderr}`}`);
  }
  const published = [...messages(run.stdout)].find((m) => m.method === "textDocument/publishDiagnostics");
  return (published?.params.diagnostics ?? []).map((d) => ({
    ruleId: d.code ?? null,
    severity: d.severity === 1 ? 2 : 1,
    message: d.message,
    line: d.range.start.line + 1,
    column: d.range.start.character + 1,
    endLine: d.range.end.line + 1,
    endColumn: d.range.end.character + 1,
  }));
}

/** `own`: does ESLint check the file with its own rules too? */
function processor(name, own) {
  const findings = new Map();
  return {
    meta: { name: `@duxit/eslint-plugin/${name}`, version },
    // The text is unchanged, so fixes of other rules still fit.
    supportsAutofix: true,
    preprocess(text, filename) {
      findings.set(filename, check(text, filename));
      return own ? [text] : [];
    },
    postprocess(blocks, filename) {
      const ours = findings.get(filename) ?? [];
      findings.delete(filename);
      return [...blocks.flat(), ...ours].sort((a, b) => a.line - b.line || a.column - b.column);
    },
  };
}

module.exports = {
  meta: { name: "@duxit/eslint-plugin", version },
  processors: {
    /** Duxit's findings beside those of ESLint's own rules. */
    check: processor("check", true),
    /** Only Duxit's findings, for files that ESLint has no parser for. */
    only: processor("only", false),
  },
};
