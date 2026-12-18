//! `duxit mcp` over real stdio, as an agent runs it.

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn agents_ask_for_rules_explanations_and_checks() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "duxit.json",
        r#"{"plugins": ["@duxit/angular"], "ignore": ["gen/**"]}"#,
    );
    write(root, "src/a.scss", ".a { padding: 1rem; }\n");
    let mut child = Command::new(env!("CARGO_BIN_EXE_duxit"))
        .arg("mcp")
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut id = 0;
    let mut call = |method: &str, params: Value| -> Value {
        id += 1;
        let msg = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        writeln!(stdin, "{msg}").unwrap();
        // A notification in between gets no reply, so the next line is ours.
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#
        )
        .unwrap();
        stdin.flush().unwrap();
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        let reply: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(reply["id"], id, "{reply}");
        reply["result"].clone()
    };
    let text = |r: &Value| r["content"][0]["text"].as_str().unwrap().to_string();

    let init = call(
        "initialize",
        json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}),
    );
    assert_eq!(init["protocolVersion"], "2025-06-18");
    assert_eq!(init["serverInfo"]["name"], "duxit");

    let tools = call("tools/list", json!({}));
    let names: Vec<&str> = tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["rules_for_file", "explain_rule", "check"]);

    // A file that does not exist yet still gets its rules.
    let r = call(
        "tools/call",
        json!({"name": "rules_for_file", "arguments": {"path": "src/new.scss"}}),
    );
    assert_eq!(r["isError"], false);
    assert!(text(&r).contains("- duxit/no-px ("), "{}", text(&r));
    assert!(
        !text(&r).contains("no-join-comma"),
        "a TS/HTML rule: {}",
        text(&r)
    );
    let r = call(
        "tools/call",
        json!({"name": "rules_for_file", "arguments": {"path": "gen/x.scss"}}),
    );
    assert!(text(&r).contains("ignored"), "{}", text(&r));

    let r = call(
        "tools/call",
        json!({"name": "explain_rule", "arguments": {"rule": "duxit/no-px"}}),
    );
    assert!(text(&r).starts_with("duxit/no-px  ("), "{}", text(&r));
    let r = call(
        "tools/call",
        json!({"name": "explain_rule", "arguments": {"rule": "acme/nope"}}),
    );
    assert_eq!(r["isError"], true);

    // A draft is checked without being written; the file on disk is clean.
    let r = call(
        "tools/call",
        json!({"name": "check", "arguments": {"path": "src/a.scss", "content": ".a { padding: 24px; }\n"}}),
    );
    assert!(text(&r).contains("duxit/no-px"), "{}", text(&r));
    let r = call(
        "tools/call",
        json!({"name": "check", "arguments": {"path": "src/a.scss"}}),
    );
    assert!(text(&r).contains("No problems"), "{}", text(&r));
    let r = call("tools/call", json!({"name": "check", "arguments": {}}));
    assert_eq!(r["isError"], true);
    assert!(text(&r).contains("`path`"), "{}", text(&r));

    drop(call);
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

#[test]
fn a_bad_line_does_not_stop_the_server() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("duxit.json"), "{}").unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_duxit"))
        .arg("mcp")
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"\xff\xfe not utf-8\n").unwrap();
    stdin
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\"}\n")
        .unwrap();
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let replies: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(replies[0]["error"]["code"], -32700);
    assert_eq!(replies[1]["id"], 7);
}
