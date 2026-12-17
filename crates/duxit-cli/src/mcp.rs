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

pub fn run() -> Result<(), Error> {
    let cwd = std::env::current_dir().map_err(|e| Error::new(format!("current folder: {e}")))?;
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| Error::new(format!("mcp: {e}")))?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = handle(&cwd, &line) {
            writeln!(stdout, "{reply}")
                .and_then(|()| stdout.flush())
                .map_err(|e| Error::new(format!("mcp: {e}")))?;
        }
    }
    Ok(())
}

/// The reply to one message; `None` for a notification.
fn handle(cwd: &Path, line: &str) -> Option<Value> {
    let Ok(msg) = serde_json::from_str::<Value>(line) else {
        return Some(error(Value::Null, -32700, "not valid JSON"));
    };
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
                "instructions": "duxit checks TypeScript, Angular templates and SCSS against the project's rules. Before you write a file, call rules_for_file; after a draft, call check with its text.",
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => {
            let args = &params["arguments"];
            let out = match params["name"].as_str().unwrap_or("") {
                "rules_for_file" => rules_for_file(cwd, str_arg(args, "path")),
                "explain_rule" => explain_rule(cwd, str_arg(args, "rule")),
                "check" => check(cwd, str_arg(args, "path"), args["content"].as_str()),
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

fn tools() -> Value {
    let path = json!({"type": "string", "description": "File path, absolute or relative to the project folder."});
    let read_only = json!({"readOnlyHint": true, "openWorldHint": false});
    json!([
        {
            "name": "rules_for_file",
            "title": "Rules for a file",
            "description": "The duxit rules that apply to a file (it need not exist yet): id, severity and what each wants. Call it before you write the file.",
            "inputSchema": {"type": "object", "properties": {"path": path}, "required": ["path"]},
            "annotations": read_only,
        },
        {
            "name": "explain_rule",
            "title": "Explain a rule",
            "description": "The full text of a duxit rule: why it exists, what to do instead, its options.",
            "inputSchema": {"type": "object", "properties": {"rule": {"type": "string", "description": "Rule id, for example duxit/no-px."}}, "required": ["rule"]},
            "annotations": read_only,
        },
        {
            "name": "check",
            "title": "Check a file",
            "description": "Check a file with duxit and list its problems. Give `content` to check a draft without writing it; without it, the file on disk is checked.",
            "inputSchema": {"type": "object", "properties": {
                "path": path,
                "content": {"type": "string", "description": "The file's text to check instead of the file on disk."},
            }, "required": ["path"]},
            "annotations": read_only,
        },
    ])
}

/// The project around `path`, its root-relative name and the absolute path.
fn project_for(cwd: &Path, path: Result<&str, Error>) -> Result<(Project, String, PathBuf), Error> {
    let path = cwd.join(path?);
    // The file may not exist yet: find the project from its nearest folder.
    let dir = path
        .ancestors()
        .skip(1)
        .find(|d| d.is_dir())
        .ok_or_else(|| Error::new(format!("{}: no such folder", path.display())))?;
    let root = find_root(dir)?;
    let canonical = dir.canonicalize().map_err(|e| Error::new(e.to_string()))?;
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

    #[test]
    fn negotiates_the_protocol_version() {
        let init = |v: &str| {
            let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": v}});
            handle(Path::new("/"), &msg.to_string()).unwrap()["result"]["protocolVersion"].clone()
        };
        assert_eq!(init("2025-06-18"), "2025-06-18");
        assert_eq!(init("2099-01-01"), VERSIONS[0]);
        // Notifications get no reply; bad JSON gets a parse error.
        assert_eq!(
            handle(
                Path::new("/"),
                r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#
            ),
            None
        );
        assert_eq!(
            handle(Path::new("/"), "{").unwrap()["error"]["code"],
            -32700
        );
    }
}
