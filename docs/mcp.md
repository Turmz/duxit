# Agent support: `duxit mcp`

`duxit mcp` is an MCP server on stdin/stdout (PLAN.md decision 9, "later"). The Claude Code
hook (`docs/phase-4.md`) tells an agent about problems *after* it edits. The MCP server lets
an agent ask *before* it writes, and lets agents without a shell (Claude Desktop, Cursor
chat) use duxit at all.

| Tool | Input | What it gives |
|---|---|---|
| `rules_for_file` | `path` | The rules that apply to a file (it need not exist yet): id, severity, and the first paragraph of each rule. A file in `ignore` gets "no rules apply". |
| `explain_rule` | `rule` | The full rule text, its options and its source file, as `duxit explain`. |
| `check` | `path`, optional `content` | duxit's problems in the file, as in `duxit check` (all of them, `edit` phase). With `content`, a draft is checked without writing it. |

The `check` tool leaves the file untouched. **Review only (not applied)**
shows the original and proposed text. A safe fix can be applied separately
with `duxit check --fix`. Review-only suggestions require a manual edit.

By default, the server only reads. A tool error (no `duxit.json`, unknown rule) comes back as a result
with `isError: true`, so the agent can read it.

The server finds the project from the folder it starts in (`explain_rule`) or from the file
path (`rules_for_file`, `check`). Relative paths are relative to the folder it starts in.

## Set up

Your agent starts the server itself. If you run `duxit mcp` in a terminal, it prints one
line and waits for a client. Press Ctrl-C to stop it.

### Claude Code

On Ubuntu and macOS, run these commands from the project directory with a
version of Duxit that supports `init --mcp`.

```sh
npm i -D @duxit/cli
npx duxit init --mcp
```

This adds the read-only server to `.mcp.json` beside the nearest `duxit.json`.
If no project exists, Duxit creates one in the current directory. Claude Code
asks each person before it starts a project server.

- Use `npx duxit init --agent claude --mcp` to install both the hooks and server.
  Without `--mcp`, installing the hooks leaves `.mcp.json` alone.
- With a local or hoisted npm binary, the generated command is
  `npx --offline --no-install duxit mcp`. On Windows, Duxit prefixes this
  with `cmd.exe /d /c` to run the npm shim. When sharing the file across
  operating systems, adjust the launcher accordingly. Both run offline.
  Otherwise, the client must have `duxit` on its PATH.
- Duxit keeps other servers and leaves an existing `mcpServers.duxit` entry
  unchanged. To switch launchers later, edit that entry yourself.

With Duxit 0.2.0, use `claude mcp add --scope project duxit -- npx duxit mcp`.

### Other clients

Cursor (`.cursor/mcp.json`) and Claude Desktop (`claude_desktop_config.json`
on macOS) use the same shape.

```json
{
  "mcpServers": {
    "duxit": { "command": "npx", "args": ["duxit", "mcp"] }
  }
}
```

Claude Desktop starts servers outside your project, so give it the full path to the duxit
binary and pass absolute file paths to the tools; `explain_rule` needs the server to start
in the project folder.

## Propose a rule for human review

Start the server in a trusted project with `duxit mcp --allow-proposals` to
enable the `propose` tool. In an MCP client using npx, set `args` to
`["duxit", "mcp", "--allow-proposals"]` with a local installation that supports
the flag. If you used `init --mcp`, append `--allow-proposals` to the existing
argument list instead. The server finds the nearest `duxit.json` at startup.

Pass one string argument, `content`, containing a complete [Markdown rule](rules.md).
The tool tests the rule, including any JavaScript checks, against its pass and
fail examples. If a fixture fails, the result explains why and no proposal is saved.
Fixture file paths must be relative and cannot contain a colon.

For example, a successful proposal for `team/no-marquee` creates
`.duxit/proposals/team--no-marquee.md`. The client cannot choose a path,
replace a pending draft, or activate the rule. A person reviews the proposal
and runs `duxit accept team--no-marquee` in a terminal to accept it.
Keep `.duxit/rules` separate from `.duxit/proposals`. The server also refuses
to save proposals while an active Markdown rule link is broken, because
creating a draft could make that link load the rule before review.

To revise a pending proposal, use `duxit propose <file>` from the CLI.

## Tests

- `crates/duxit-cli/tests/mcp.rs` runs `duxit mcp` over real stdio: version negotiation,
  the tool list, rules for a new and for an ignored file, explain (found and not found),
  a check of a draft and of the file on disk, and a missing argument. It also checks opt-in proposals, failed fixtures,
  duplicate drafts and redirected directories (Unix).

- The Ubuntu and macOS npm jobs start the generated command, request the
  tool list over stdio and verify that `check` is available and `propose` is absent.

### Real clients

On 2026-12-24, Claude Code 2.1.357 and Gemini CLI 0.74.1 ran the server on
Linux x64. A scripted local model chose the tool calls. In both clients:

| Check | Result |
| --- | --- |
| `check` on a saved file | The same report as `duxit check --phase edit`, word for word |
| `check` on an unsaved draft | The same report as for a saved file with that text. The saved file did not change |
| Default server | Offers three tools. `propose` is not one of them |
| `--allow-proposals` | Saves the proposal. The rule is not active, and `duxit accept` refuses to run without a terminal |

Repeat it with [`scripts/live/mcp.mjs`](../scripts/live/mcp.mjs), or run the
[Live clients workflow](../.github/workflows/live-clients.yml).

## Known gaps

- Not tested in Cursor or Claude Desktop, which need an account or a desktop app.
- Each call loads the project again (a few ms in the tests; not measured on a large repo).
