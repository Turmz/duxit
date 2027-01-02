//! `duxit mcp`: an MCP server over stdio (PLAN.md decision 9, "later").
//! Agents ask before they write: which rules apply to a file, what a rule
//! says, and what duxit finds in a draft. Messages are JSON-RPC, one per
//! line (the MCP stdio transport).

use duxit_core::engine::{Project, find_root};
use duxit_core::policy::Phase;
use duxit_core::{Error, report};
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

/// Protocol versions this server speaks, newest first.
const VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

pub fn run(allow_proposals: bool) -> Result<(), Error> {
    let cwd = std::env::current_dir().map_err(|e| Error::new(format!("current folder: {e}")))?;
    // Pin the write destination at startup. Tool arguments cannot select a project.
    let proposal_root = allow_proposals.then(|| find_root(&cwd)).transpose()?;
    let mut stdin = std::io::stdin().lock();
    let mut stdout = std::io::stdout();
    let mut line = Vec::new();
    loop {
        line.clear();
        // Bytes, not `lines()`: a line that is not UTF-8 gets a parse error
        // reply instead of stopping the server.
        let n = stdin
            .read_until(b'\n', &mut line)
            .map_err(|e| Error::new(format!("mcp: {e}")))?;
        if n == 0 {
            break;
        }
        if line.trim_ascii().is_empty() {
            continue;
        }
        if let Some(reply) = handle(&cwd, proposal_root.as_deref(), &line) {
            writeln!(stdout, "{reply}")
                .and_then(|()| stdout.flush())
                .map_err(|e| Error::new(format!("mcp: {e}")))?;
        }
    }
    Ok(())
}

/// The reply to one line; `None` when it holds only notifications.
fn handle(cwd: &Path, proposal_root: Option<&Path>, line: &[u8]) -> Option<Value> {
    let Ok(msg) = serde_json::from_slice::<Value>(line) else {
        return Some(error(Value::Null, -32700, "not valid JSON"));
    };
    match msg {
        // A batch (protocol 2025-03-26): one reply array for its requests.
        Value::Array(batch) if batch.is_empty() => Some(error(Value::Null, -32600, "empty batch")),
        Value::Array(batch) => {
            let replies: Vec<Value> = batch
                .into_iter()
                .filter_map(|m| reply(cwd, proposal_root, m))
                .collect();
            (!replies.is_empty()).then_some(Value::Array(replies))
        }
        msg => reply(cwd, proposal_root, msg),
    }
}

/// The reply to one message; `None` for a notification.
fn reply(cwd: &Path, proposal_root: Option<&Path>, msg: Value) -> Option<Value> {
    let id = msg.get("id")?.clone();
    let params = &msg["params"];
    let result = match msg["method"].as_str().unwrap_or("") {
        "initialize" => {
            let asked = params["protocolVersion"].as_str().unwrap_or("");
            let version = VERSIONS
                .iter()
                .find(|v| **v == asked)
                .unwrap_or(&VERSIONS[0]);
            json!({
                "protocolVersion": version,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "duxit", "version": duxit_core::VERSION},
                "instructions": "duxit checks JavaScript, TypeScript, Angular, React, Vue, Svelte, CSS and SCSS against the project's rules. Before you write a file, call rules_for_file; after a draft, call check with its text.",
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools(proposal_root.is_some())}),
        "tools/call" => {
            let args = &params["arguments"];
            let out = match params["name"].as_str().unwrap_or("") {
                "rules_for_file" => rules_for_file(cwd, str_arg(args, "path")),
                "explain_rule" => explain_rule(cwd, str_arg(args, "rule")),
                "check" => check(cwd, str_arg(args, "path"), args["content"].as_str()),
                "propose" => propose(proposal_root, args),
                name => Err(Error::new(format!("no tool `{name}`"))),
            };
            // A tool error is a result the agent reads, not a protocol error.
            match out {
                Ok(text) => json!({"content": [{"type": "text", "text": text}], "isError": false}),
                Err(e) => json!({"content": [{"type": "text", "text": e.0}], "isError": true}),
            }
        }
        method => {
            return Some(error(
                id,
                -32601,
                &format!("duxit does not handle {method}"),
            ));
        }
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

fn error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn str_arg<'a>(args: &'a Value, name: &str) -> Result<&'a str, Error> {
    args[name]
        .as_str()
        .ok_or_else(|| Error::new(format!("missing string argument `{name}`")))
}

fn tools(allow_proposals: bool) -> Vec<Value> {
    let path = json!({"type": "string", "description": "File path, absolute or relative to the project folder."});
    let read_only = json!({"readOnlyHint": true, "openWorldHint": false});
    let mut tools = vec![
        json!({
            "name": "rules_for_file",
            "title": "Rules for a file",
            "description": "The rules and review questions for a file, even before it exists. Review questions are advisory. Call it before you write the file.",
            "inputSchema": {"type": "object", "properties": {"path": path}, "required": ["path"]},
            "annotations": read_only,
        }),
        json!({
            "name": "explain_rule",
            "title": "Explain a rule",
            "description": "The full text of a duxit rule: why it exists, what to do instead, its options.",
            "inputSchema": {"type": "object", "properties": {"rule": {"type": "string", "description": "Rule id, for example duxit/img-alt."}}, "required": ["rule"]},
            "annotations": read_only,
        }),
        json!({
            "name": "check",
            "title": "Check a file",
            "description": "Check a file with duxit and list its problems. Give `content` to check a draft without writing it; without it, the file on disk is checked.",
            "inputSchema": {"type": "object", "properties": {
                "path": path,
                "content": {"type": "string", "description": "The file's text to check instead of the file on disk."},
            }, "required": ["path"]},
            "annotations": read_only,
        }),
    ];
    if allow_proposals {
        tools.push(json!({
            "name": "propose",
            "title": "Propose a Duxit rule",
            "description": "Test a complete Markdown rule with pass and fail fixtures. Save a new proposal for a person to review, without activating it or replacing an existing proposal.",
            "inputSchema": {"type":"object", "properties": {
                "content":{"type":"string", "description":"Rule Markdown including front matter, prose, check and fixtures."}
            }, "required":["content"], "additionalProperties":false},
            "annotations":{"readOnlyHint":false,"destructiveHint":false,"openWorldHint":false}
        }));
    }
    tools
}

fn propose(root: Option<&Path>, args: &Value) -> Result<String, Error> {
    let root = root.ok_or_else(|| Error::new("propose requires duxit mcp --allow-proposals"))?;
    let content = str_arg(args, "content")?;
    if args.as_object().is_some_and(|obj| obj.len() != 1) {
        return Err(Error::new("propose accepts only content"));
    }
    let (id, test) = duxit_core::proposal::propose_new(root, content, "MCP proposal")?;
    if !test.ok() {
        return Err(Error::new(format!(
            "Not proposed: {}",
            test.failures.join("\n")
        )));
    }
    Ok(format!(
        "Proposed {} as {}. A person can review it with duxit accept {id}.",
        test.rule, test.path
    ))
}

/// The project around `path`, its root-relative name and the absolute path.
fn project_for(cwd: &Path, path: Result<&str, Error>) -> Result<(Project, String, PathBuf), Error> {
    let path = crate::agent::lexical(&cwd.join(path?));
    // The file may not exist yet: find the project from its nearest folder.
    let dir = path
        .ancestors()
        .skip(1)
        .find(|d| d.is_dir())
        .ok_or_else(|| Error::new(format!("{}: no such folder", path.display())))?;
    let root = find_root(dir)?;
    let canonical = dunce::canonicalize(dir).map_err(|e| Error::new(e.to_string()))?;
    let path = canonical.join(path.strip_prefix(dir).unwrap_or(&path));
    let mut project = Project::load(&root)?;
    project.load_baseline()?;
    let rel = project.rel(&path);
    Ok((project, rel, path))
}

fn rules_for_file(cwd: &Path, path: Result<&str, Error>) -> Result<String, Error> {
    let (project, rel, _) = project_for(cwd, path)?;
    if project.ignore.is_match(&rel) {
        return Ok(format!("{rel} is ignored in duxit.json: no rules apply."));
    }
    let mut out = String::new();
    for r in project.rules.iter().filter(|r| r.applies_to(&rel)) {
        // The first paragraph says what the rule wants; explain_rule has the rest.
        let summary = r.rule.prose.trim().split("\n\n").next().unwrap_or("");
        out.push_str(&format!(
            "- {} ({}): {}\n",
            r.rule.id,
            r.severity.as_str(),
            summary.replace('\n', " ")
        ));
    }
    out.push_str(&duxit_core::review::guidance(
        &project,
        std::slice::from_ref(&rel),
    ));
    Ok(match out.is_empty() {
        true => format!("No duxit rules apply to {rel}."),
        false => format!("duxit rules for {rel} (explain_rule gives the full text):\n{out}"),
    })
}

fn explain_rule(cwd: &Path, rule: Result<&str, Error>) -> Result<String, Error> {
    let rule = rule?;
    let project = Project::load(&find_root(cwd)?)?;
    crate::explain_text(&project, rule)
}

fn check(cwd: &Path, path: Result<&str, Error>, content: Option<&str>) -> Result<String, Error> {
    let (project, rel, path) = project_for(cwd, path)?;
    if project.ignore.is_match(&rel) {
        return Ok(format!("{rel} is ignored in duxit.json: not checked."));
    }
    let bytes = match content {
        Some(c) => c.as_bytes().to_vec(),
        None => std::fs::read(&path).map_err(|e| Error::new(format!("{rel}: {e}")))?,
    };
    let outcome = project.check_contents(&[(path, bytes)], Some(Phase::Edit))?;
    Ok(report::text(&outcome, &report::rule_info(&project), 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handle(line: &[u8]) -> Option<Value> {
        super::handle(Path::new("/"), None, line)
    }

    #[test]
    fn negotiates_the_protocol_version() {
        let init = |v: &str| {
            let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": v}});
            handle(msg.to_string().as_bytes()).unwrap()["result"]["protocolVersion"].clone()
        };
        assert_eq!(init("2025-06-18"), "2025-06-18");
        assert_eq!(init("2099-01-01"), VERSIONS[0]);
        // Notifications get no reply; bad JSON and bad UTF-8 get a parse error.
        let note = br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
        assert_eq!(handle(note), None);
        assert_eq!(handle(b"{").unwrap()["error"]["code"], -32700);
        assert_eq!(handle(b"\xff\xfe").unwrap()["error"]["code"], -32700);
    }

    #[test]
    fn batches_get_one_reply_array() {
        let batch = br#"[{"jsonrpc":"2.0","id":1,"method":"ping"},
            {"jsonrpc":"2.0","method":"notifications/initialized"},
            {"jsonrpc":"2.0","id":2,"method":"tools/list"}]"#;
        let r = handle(batch).unwrap();
        let ids: Vec<_> = r
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["id"].clone())
            .collect();
        assert_eq!(ids, [json!(1), json!(2)]);
        // Only notifications: no reply. Empty: invalid request.
        assert_eq!(handle(br#"[{"jsonrpc":"2.0","method":"x"}]"#), None);
        assert_eq!(handle(b"[]").unwrap()["error"]["code"], -32600);
    }
}
