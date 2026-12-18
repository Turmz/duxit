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

By default, the server only reads. A tool error (no `duxit.json`, unknown rule) comes back as a result
with `isError: true`, so the agent can read it.

The server finds the project from the folder it starts in (`explain_rule`) or from the file
path (`rules_for_file`, `check`). Relative paths are relative to the folder it starts in.

## Set up

The commands are the same on Ubuntu and macOS. Use `npx duxit mcp` after `npm i -D @duxit/cli`,
or the full path to a built binary (`/path/to/duxit/target/release/duxit mcp`) until the
first npm release.

**Claude Code**, for everyone who works in the repository (writes `.mcp.json`; Claude Code
asks each person once before it starts a project server):

```sh
claude mcp add --scope project duxit -- npx duxit mcp
```

**Other MCP clients** (Cursor `.cursor/mcp.json`, Claude Desktop
`claude_desktop_config.json` on macOS) use the same shape:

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
the flag. The server finds the nearest `duxit.json` at startup.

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

## Known gaps

- Tested only with the test client, not yet with Claude Code, Cursor or Claude Desktop.
- `init --agent claude` does not add the MCP server; run the `claude mcp add` command above.
- Each call loads the project again (a few ms in the tests; not measured on a large repo).
