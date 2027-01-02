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
        r#"{"plugins": ["@duxit/no-px", "@duxit/standard-rules", "@duxit/angular"], "ignore": ["gen/**"]}"#,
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

    // A draft that repairs the token file on disk is not told that it crashed.
    write(
        root,
        "src/tokens.scss",
        ":root { --app-a: 1px; }\n@layer base );",
    );
    write(
        root,
        ".duxit/rules/known-token.md",
        "---\nid: team/known-token\nseverity: error\nfiles: [\"src/tokens.scss\"]\noptions:\n  prefix: \"--app-\"\n  sources: [\"src/tokens.scss\"]\n---\nUse a known token.\n\n```check\nbuiltin: custom-property-defined\n```\n",
    );
    let r = call(
        "tools/call",
        json!({"name": "check", "arguments": {"path": "src/tokens.scss"}}),
    );
    assert!(text(&r).contains("parser crashed"), "{}", text(&r));
    let r = call(
        "tools/call",
        json!({"name": "check", "arguments": {"path": "src/tokens.scss", "content": ":root { --app-a: 1rem; }\n.a { margin: var(--app-a); }\n"}}),
    );
    assert!(text(&r).contains("No problems"), "{}", text(&r));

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

    assert!(
        !text(&call(
            "tools/call",
            json!({"name":"rules_for_file","arguments":{"path":"page.vue"}})
        ))
        .contains("Unslop visual review")
    );
    write(
        root,
        "duxit.json",
        r#"{"plugins":["@duxit/no-px", "@duxit/standard-rules","@duxit/angular"]}"#,
    );
    let draft = call(
        "tools/call",
        json!({"name":"check","arguments":{"path":"src/a.scss","content":"input { font-size: .875rem; padding: 8px; }"}}),
    );
    let report = text(&draft);
    assert!(
        report.contains("Review only (not applied)\n    - .875rem\n    + 1rem"),
        "{report}"
    );
    assert!(report.contains("fix: replace with `0.5rem`"));
    assert_eq!(
        std::fs::read_to_string(root.join("src/a.scss")).unwrap(),
        ".a { padding: 1rem; }\n"
    );

    write(
        root,
        "duxit.json",
        r#"{"plugins":["@duxit/no-px", "@duxit/unslop"]}"#,
    );
    let r = call(
        "tools/call",
        json!({"name":"rules_for_file","arguments":{"path":"page.vue"}}),
    );
    assert!(text(&r).contains("unslop/no-heavy-type"));
    assert!(text(&r).contains("Unslop visual review"));
    assert!(text(&r).contains("10. Does the mobile layout"));
    let r = call(
        "tools/call",
        json!({"name":"rules_for_file","arguments":{"path":"server.ts"}}),
    );
    assert!(!text(&r).contains("Unslop visual review"));
    write(
        root,
        ".duxit/review/view-model.md",
        include_str!("../../../docs/examples/view-model.md"),
    );
    write(
        root,
        ".duxit/review/team.md",
        "---\nid: team/general\nfiles: ['apps/**']\n---\nWhat did you verify?",
    );
    let ask = |path: &str| json!({"name":"rules_for_file","arguments":{"path":path}});
    let result = text(&call("tools/call", ask("apps/shop/CartViewModel.ts")));
    assert!(
        result.contains("finish out of order") && result.contains("What did you verify?"),
        "{result}"
    );
    assert!(!result.contains("files:"));
    let result = text(&call("tools/call", ask("apps/shop/cart.vue")));
    assert!(result.contains("Unslop visual review") && result.contains("What did you verify?"));
    assert!(!result.contains("finish out of order"));
    write(
        root,
        ".duxit/review/bad.md",
        "---\nid: team/general\nfiles: ['[']\n---\nBad glob",
    );
    write(root, ".duxit/review/z.md", "No header");
    let reply = call("tools/call", ask("apps/shop/cart.vue"));
    assert_ne!(reply["isError"], true);
    for expected in [
        "bad.md",
        "z.md",
        "What did you verify?",
        "unslop/no-heavy-type",
        "Unslop visual review",
    ] {
        assert!(text(&reply).contains(expected), "{}", text(&reply));
    }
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
    // `new/` does not exist yet.
    let check = json!({"jsonrpc": "2.0", "id": 8, "method": "tools/call",
        "params": {"name": "rules_for_file", "arguments": {"path": "new/../a.css"}}});
    writeln!(stdin, "{check}").unwrap();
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
    let text = &replies[2]["result"]["content"][0]["text"];
    assert_eq!(text, "No duxit rules apply to a.css.");
}

const RULE: &str = "---\nid: team/no-marquee\nseverity: error\n---\nNo marquee.\n\n```check\ntemplate.element: marquee\n```\n\n```fail\n<marquee>x</marquee>\n```\n\n```pass\n<p>x</p>\n```\n";

fn proposals(root: &Path, enabled: bool, args: &[Value]) -> Vec<Value> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_duxit"));
    command.arg("mcp");
    if enabled {
        command.arg("--allow-proposals");
    }
    let mut child = command
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    writeln!(
        stdin,
        "{}",
        json!({"jsonrpc":"2.0","id":0,"method":"tools/list"})
    )
    .unwrap();
    for (i, arguments) in args.iter().enumerate() {
        writeln!(
            stdin,
            "{}",
            json!({"jsonrpc":"2.0","id":i+1,"method":"tools/call",
            "params":{"name":"propose","arguments":arguments}})
        )
        .unwrap();
    }
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| {
            let reply: Value = serde_json::from_str(line).unwrap();
            reply["result"].clone()
        })
        .collect()
}

#[test]
fn proposals_require_opt_in_and_never_activate_or_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "duxit.json", "{}");
    let valid = json!({"content":RULE});
    let disabled = proposals(root, false, std::slice::from_ref(&valid));
    assert_eq!(disabled[1]["isError"], true);
    assert!(!root.join(".duxit").exists());

    let invalid = proposals(
        root,
        true,
        &[
            json!({"content": RULE.replace("<p>x</p>", "<marquee>bad</marquee>")}),
            json!({"content": RULE.replace("team/no-marquee", "duxit/no-px")}),
            json!({"content": RULE, "path":"elsewhere"}),
            json!({}),
        ],
    );
    assert_eq!(invalid.len(), 5);
    for result in &invalid[1..] {
        assert_eq!(result["isError"], true, "{result}");
    }
    assert!(
        invalid[1]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("pass")
    );
    assert!(!root.join(".duxit").exists());

    std::fs::create_dir(root.join("src")).unwrap();
    let replies = proposals(
        &root.join("src"),
        true,
        &[
            valid,
            json!({"content":RULE.replace("No marquee.", "Changed.")}),
        ],
    );
    let tool = &replies[0]["tools"][3];
    assert_eq!(tool["name"], "propose");
    assert_eq!(tool["annotations"]["readOnlyHint"], false);
    assert_eq!(replies[1]["isError"], false, "{}", replies[1]);
    assert!(
        replies[1]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("duxit accept team--no-marquee")
    );
    assert_eq!(replies[2]["isError"], true);
    assert_eq!(
        std::fs::read_to_string(root.join(".duxit/proposals/team--no-marquee.md")).unwrap(),
        RULE
    );
    assert!(!root.join(".duxit/rules").exists());
}

#[cfg(unix)]
#[test]
fn proposals_cannot_follow_redirected_directories() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "duxit.json", "{}");
    let rules = root.join(".duxit/rules");
    std::fs::create_dir_all(&rules).unwrap();
    std::os::unix::fs::symlink(&rules, root.join(".duxit/proposals")).unwrap();
    let replies = proposals(root, true, &[json!({"content":RULE})]);
    assert_eq!(replies[1]["isError"], true);
    assert_eq!(rules.read_dir().unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn proposals_cannot_be_loaded_as_active_rules() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "duxit.json", "{}");
    let drafts = root.join(".duxit/proposals");
    std::fs::create_dir_all(&drafts).unwrap();
    std::os::unix::fs::symlink("proposals", root.join(".duxit/rules")).unwrap();
    let replies = proposals(root, true, &[json!({"content":RULE})]);
    assert_eq!(replies[1]["isError"], true);
    assert_eq!(drafts.read_dir().unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn proposals_cannot_activate_a_dangling_rule_link() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "duxit.json", "{}");
    let rules = root.join(".duxit/rules");
    std::fs::create_dir_all(&rules).unwrap();
    let draft = root.join(".duxit/proposals/team--no-marquee.md");
    std::os::unix::fs::symlink(&draft, rules.join("active.md")).unwrap();
    let replies = proposals(root, true, &[json!({"content":RULE})]);
    assert_eq!(replies[1]["isError"], true);
    assert!(!draft.exists());
    std::fs::remove_file(rules.join("active.md")).unwrap();
    write(
        root,
        ".duxit/rules/other.md",
        &RULE.replace("team/no-marquee", "team/other"),
    );
    let replies = proposals(root, true, &[json!({"content":RULE})]);
    assert_eq!(replies[1]["isError"], false);
    assert_eq!(std::fs::read_to_string(draft).unwrap(), RULE);
}

/// A person who starts a server by hand sees why it waits. A client does not.
#[cfg(target_os = "linux")]
#[test]
fn servers_say_that_they_wait_only_in_a_terminal() {
    let exe = env!("CARGO_BIN_EXE_duxit");
    for server in ["mcp", "lsp"] {
        let run = |command: &mut Command| {
            let out = command.stdin(Stdio::null()).output().unwrap();
            [out.stdout, out.stderr]
                .map(|b| String::from_utf8(b).unwrap())
                .concat()
        };
        // `script` gives the command a terminal.
        let terminal =
            run(Command::new("script").args(["-qec", &format!("'{exe}' {server}"), "/dev/null"]));
        assert!(terminal.contains("duxit: waiting for"), "{terminal}");
        let piped = run(Command::new(exe).arg(server));
        assert!(!piped.contains("waiting for"), "{piped}");
    }
}
