//! `duxit lsp` over real stdio, as an editor runs it.

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

/// The `file://` URL of `rel` in `root`, as an editor sends it.
fn url(root: &Path, rel: &str) -> String {
    let p = root.join(rel).to_string_lossy().into_owned();
    // `canonicalize` on Windows gives `\\?\C:\...`; editors send `C:/...`.
    let p = p.trim_start_matches(r"\\?\").replace('\\', "/");
    let p = p.trim_end_matches('/');
    if cfg!(windows) {
        format!("file:///{p}")
    } else {
        format!("file://{p}")
    }
}

struct Client {
    child: Child,
    stdin: ChildStdin,
    /// Messages from the server, read on their own thread so a silent
    /// server fails the test instead of hanging it.
    messages: Receiver<Value>,
    next_id: i64,
}

impl Client {
    fn start(root: &Path, capabilities: Value) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_duxit"))
            .arg("lsp")
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let (tx, messages) = channel();
        std::thread::spawn(move || {
            loop {
                let mut len = 0;
                loop {
                    let mut line = String::new();
                    if stdout.read_line(&mut line).unwrap_or(0) == 0 {
                        return;
                    }
                    let line = line.trim_end();
                    if line.is_empty() {
                        break;
                    }
                    if let Some(n) = line.strip_prefix("Content-Length: ") {
                        len = n.parse().unwrap();
                    }
                }
                let mut body = vec![0; len];
                if stdout.read_exact(&mut body).is_err() {
                    return;
                }
                if tx.send(serde_json::from_slice(&body).unwrap()).is_err() {
                    return;
                }
            }
        });
        let mut c = Client {
            child,
            stdin,
            messages,
            next_id: 0,
        };
        let uri = url(root, "");
        let init = c.request(
            "initialize",
            json!({"processId": null, "rootUri": uri, "capabilities": capabilities}),
        );
        assert_eq!(init["serverInfo"]["name"], "duxit");
        assert_eq!(
            init["capabilities"]["codeActionProvider"]["codeActionKinds"],
            json!(["quickfix", "source.fixAll.duxit"])
        );
        c.notify("initialized", json!({}));
        c
    }

    fn send(&mut self, msg: Value) {
        let body = msg.to_string();
        write!(self.stdin, "Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        self.stdin.flush().unwrap();
    }

    fn read(&mut self) -> Value {
        self.messages
            .recv_timeout(Duration::from_secs(30))
            .expect("no message from the server in 30 s")
    }

    fn notify(&mut self, method: &str, params: Value) {
        self.send(json!({"jsonrpc": "2.0", "method": method, "params": params}));
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let msg = self.read();
            if msg["id"] == id {
                return msg["result"].clone();
            }
        }
    }

    /// The next diagnostics published for `uri`.
    fn diagnostics(&mut self, uri: &str) -> Vec<Value> {
        loop {
            let msg = self.read();
            if msg["method"] == "textDocument/publishDiagnostics" && msg["params"]["uri"] == uri {
                return msg["params"]["diagnostics"].as_array().unwrap().clone();
            }
        }
    }
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn diagnostics_while_typing_and_quick_fixes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    write(
        &root,
        "duxit.json",
        r#"{"plugins": ["@duxit/no-px", "@duxit/standard-rules", "@duxit/angular"], "ignore": ["gen/**"]}"#,
    );
    // Non-ASCII before the problem: UTF-16 and byte columns differ.
    let text = "/* é😀 */ .a { padding: 24px; }\n";
    write(&root, "a.scss", text);
    write(&root, "gen/b.scss", text);
    let uri = url(&root, "a.scss");
    let mut c = Client::start(&root, json!({}));

    c.notify(
        "textDocument/didOpen",
        json!({"textDocument": {"uri": uri, "languageId": "scss", "version": 1, "text": text}}),
    );
    let diags = c.diagnostics(&uri);
    assert_eq!(diags.len(), 1, "{diags:?}");
    let d = &diags[0];
    assert_eq!(d["code"], "duxit/no-px");
    assert_eq!(d["source"], "duxit");
    let col = text[..text.find("24px").unwrap()].encode_utf16().count();
    assert_eq!(d["range"]["start"], json!({"line": 0, "character": col}));
    assert_eq!(d["range"]["end"], json!({"line": 0, "character": col + 4}));
    assert!(
        d["codeDescription"]["href"]
            .as_str()
            .unwrap()
            .ends_with("/plugins/no-px/no-px.md"),
        "{d}"
    );

    let actions = c.request(
        "textDocument/codeAction",
        json!({"textDocument": {"uri": uri}, "range": d["range"], "context": {"diagnostics": [d]}}),
    );
    let edit = &actions[0]["edit"]["changes"][&uri][0];
    assert_eq!(actions[0]["kind"], "quickfix");
    assert_eq!(edit["range"], d["range"]);
    assert_eq!(edit["newText"], "1.5rem");
    // A request for other kinds of action gets no quick fixes.
    let only = c.request(
        "textDocument/codeAction",
        json!({"textDocument": {"uri": uri}, "range": d["range"],
               "context": {"diagnostics": [d], "only": ["source.fixAll.other"]}}),
    );
    assert_eq!(only, json!([]));
    let all = c.request(
        "textDocument/codeAction",
        json!({"textDocument":{"uri": uri}, "range":d["range"],
            "context":{"diagnostics":[], "only":["source.fixAll"]}}),
    );
    assert_eq!(all[0]["kind"], "source.fixAll.duxit");
    assert_eq!(all[0]["edit"], actions[0]["edit"]);

    // Typing: the unsaved text is checked, not the file on disk.
    c.notify(
        "textDocument/didChange",
        json!({"textDocument": {"uri": uri, "version": 2}, "contentChanges": [{"text": ".a { padding: 1.5rem; }\n"}]}),
    );
    assert_eq!(c.diagnostics(&uri), Vec::<Value>::new());

    let clean = c.request(
        "textDocument/codeAction",
        json!({"textDocument":{"uri": uri}, "range":d["range"],
            "context":{"diagnostics":[], "only":["source.fixAll.duxit"]}}),
    );
    assert_eq!(clean, json!([]));

    // `ignore` in duxit.json applies in the editor too.
    let ignored = url(&root, "gen/b.scss");
    c.notify(
        "textDocument/didOpen",
        json!({"textDocument": {"uri": ignored, "languageId": "scss", "version": 1, "text": text}}),
    );
    assert_eq!(c.diagnostics(&ignored), Vec::<Value>::new());

    // A broken duxit.json shows up in the editor when the editor reports
    // the change, and the old quick fix is gone with it.
    c.notify(
        "textDocument/didChange",
        json!({"textDocument": {"uri": uri, "version": 3}, "contentChanges": [{"text": text}]}),
    );
    assert_eq!(c.diagnostics(&uri).len(), 1);
    write(&root, "duxit.json", "{ not json");
    // A plain save does not load the project again.
    c.notify(
        "textDocument/didSave",
        json!({"textDocument": {"uri": uri}}),
    );
    assert_eq!(c.diagnostics(&uri)[0]["code"], "duxit/no-px");
    let config = url(&root, "duxit.json");
    c.notify(
        "workspace/didChangeWatchedFiles",
        json!({"changes": [{"uri": config, "type": 2}]}),
    );
    let diags = c.diagnostics(&uri);
    assert!(
        diags[0]["message"]
            .as_str()
            .unwrap()
            .contains("duxit cannot load"),
        "{diags:?}"
    );
    let stale = c.request(
        "textDocument/codeAction",
        json!({"textDocument": {"uri": uri}, "range": d["range"], "context": {"diagnostics": []}}),
    );
    assert_eq!(stale, json!([]));

    assert_eq!(c.request("shutdown", Value::Null), Value::Null);
    c.notify("exit", Value::Null);
    assert!(c.child.wait().unwrap().success());
}

#[test]
fn watches_rule_files_and_versions_its_edits() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    write(
        &root,
        "duxit.json",
        r#"{"plugins": ["@duxit/no-px", "@duxit/standard-rules", "@duxit/angular"]}"#,
    );
    let text = ".a {\r  padding: 24px;\r}\r";
    let uri = url(&root, "a.scss");
    let caps = json!({"workspace": {
        "didChangeWatchedFiles": {"dynamicRegistration": true},
        "workspaceEdit": {"documentChanges": true},
    }});
    let mut c = Client::start(&root, caps);
    // The server asks the editor to watch duxit.json and the rule files.
    let reg = loop {
        let msg = c.read();
        if msg["method"] == "client/registerCapability" {
            break msg;
        }
    };
    let r = &reg["params"]["registrations"][0];
    assert_eq!(r["method"], "workspace/didChangeWatchedFiles");
    assert!(r.to_string().contains("**/duxit.json"), "{r}");

    c.notify(
        "textDocument/didOpen",
        json!({"textDocument": {"uri": uri, "languageId": "scss", "version": 7, "text": text}}),
    );
    let d = c.diagnostics(&uri)[0].clone();
    // Lone \r ends a line, as in LSP.
    assert_eq!(d["range"]["start"], json!({"line": 1, "character": 11}));
    let actions = c.request(
        "textDocument/codeAction",
        json!({"textDocument": {"uri": uri}, "range": d["range"], "context": {"diagnostics": [d]}}),
    );
    let change = &actions[0]["edit"]["documentChanges"][0];
    assert_eq!(change["textDocument"], json!({"uri": uri, "version": 7}));
    assert_eq!(change["edits"][0]["newText"], "1.5rem");

    c.notify(
        "textDocument/didChange",
        json!({
            "textDocument":{"uri":uri,"version":8},
            "contentChanges":[{"text":".a { padding: 16px;\n margin: 32px; }"}]
        }),
    );
    let ds = c.diagnostics(&uri);
    assert_eq!(ds.len(), 2);
    for kind in ["source", "source.fixAll", "source.fixAll.duxit"] {
        let actions = c.request(
            "textDocument/codeAction",
            json!({"textDocument":{"uri":uri}, "range":ds[0]["range"],
                "context":{"diagnostics":[], "only":[kind]}}),
        );
        assert_eq!(actions.as_array().unwrap().len(), 1);
        assert_eq!(actions[0]["kind"], "source.fixAll.duxit");
        let change = &actions[0]["edit"]["documentChanges"][0];
        assert_eq!(change["textDocument"], json!({"uri":uri, "version":8}));
        assert_eq!(
            change["edits"],
            json!([
                {"range":ds[1]["range"],"newText":"2rem"},
                {"range":ds[0]["range"],"newText":"1rem"}
            ])
        );
    }

    assert_eq!(c.request("shutdown", Value::Null), Value::Null);
    c.notify("exit", Value::Null);
    assert!(c.child.wait().unwrap().success());
}

#[test]
fn javascript_diagnostics() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    write(
        &root,
        "duxit.json",
        r#"{"plugins":["@duxit/standard-rules", "@duxit/angular"]}"#,
    );
    let mut c = Client::start(&root, json!({}));
    for (name, language, text) in [
        (
            "list.mjs",
            "javascript",
            "export const list = names => names.join(', ');",
        ),
        ("List.svelte", "svelte", "<p>😀 {names.join(', ')}</p>"),
        (
            "List.vue",
            "vue",
            "<template><p>😀 {{ names.join(', ') }}</p></template>",
        ),
        (
            "List.tsx",
            "typescriptreact",
            "const List = (names: string[]) => <p>{names.join(', ')}</p>;",
        ),
    ] {
        let uri = url(&root, name);
        c.notify(
            "textDocument/didOpen",
            json!({"textDocument": {
                "uri": uri, "languageId": language, "version": 1, "text": text
            }}),
        );
        let diagnostics = c.diagnostics(&uri);
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0]["code"], "duxit/no-join-comma");
        assert_eq!(
            diagnostics[0]["range"]["start"]["character"],
            text[..text.find("names.join").unwrap()]
                .encode_utf16()
                .count()
        );
    }
    assert_eq!(c.request("shutdown", Value::Null), Value::Null);
    c.notify("exit", Value::Null);
    assert!(c.child.wait().unwrap().success());
}

#[test]
fn preview_in_an_inline_template_uses_the_unsaved_utf16_range() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    write(&root, "duxit.json", "{}");
    write(
        &root,
        ".duxit/rules/label.md",
        r#"---
id: team/label
files: "**/*.ts"
severity: warning
fix: patch
---
Check the label.

```check
js: check
```

```js rule
function check(file, report) {
  for (const el of file.elements) {
    for (const attr of el.attrs) {
      if (attr.name === "old") report(attr, "Check label", "new\nlabel");
    }
  }
}
```
"#,
    );
    let uri = url(&root, "view.ts");
    let mut c = Client::start(&root, json!({}));
    let text = "@Component({\r\n  template: `😀 <input old>`\r\n}) class View {}";
    c.notify(
        "textDocument/didOpen",
        json!({"textDocument":{"uri":uri,"languageId":"typescript","version":1,"text":text}}),
    );
    let diags = c.diagnostics(&uri);
    assert_eq!(diags.len(), 1, "{diags:?}");
    let d = &diags[0];
    let col = "  template: `😀 <input ".encode_utf16().count();
    assert_eq!(
        d["range"],
        json!({"start":{"line":1,"character":col},"end":{"line":1,"character":col+3}})
    );
    assert!(
        d["message"]
            .as_str()
            .unwrap()
            .contains("Review only (not applied)\n- old\n+ new\\nlabel"),
        "{d}"
    );
    let actions = c.request(
        "textDocument/codeAction",
        json!({
            "textDocument": {"uri": uri}, "range": d["range"],
            "context": {"diagnostics": [d], "only": ["quickfix", "source.fixAll"]}
        }),
    );
    assert_eq!(actions, json!([]));
    c.request("shutdown", Value::Null);
    c.notify("exit", Value::Null);
    assert!(c.child.wait().unwrap().success());
}

#[test]
fn fix_all_keeps_only_safe_edits_when_a_preview_overlaps() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    write(
        &root,
        "duxit.json",
        r#"{"plugins":["@duxit/no-px", "@duxit/angular","@duxit/standard-rules"]}"#,
    );
    let uri = url(&root, "form.scss");
    let mut c = Client::start(
        &root,
        json!({"workspace":{"workspaceEdit":{"documentChanges":true}}}),
    );
    let text = "input { font-size: 14px; }\r\n";
    c.notify(
        "textDocument/didOpen",
        json!({"textDocument":{"uri":uri,"languageId":"scss","version":3,"text":text}}),
    );
    let diags = c.diagnostics(&uri);
    assert_eq!(diags.len(), 2, "{diags:?}");
    assert_eq!(diags[0]["range"], diags[1]["range"]);
    let quick = c.request(
        "textDocument/codeAction",
        json!({
            "textDocument": {"uri": uri}, "range": diags[0]["range"],
            "context": {"diagnostics": diags, "only": ["quickfix"]}
        }),
    );
    let safe = diags.iter().find(|d| d["code"] == "duxit/no-px").unwrap();
    assert_eq!(quick.as_array().unwrap().len(), 1);
    assert_eq!(quick[0]["kind"], "quickfix");
    assert_eq!(quick[0]["diagnostics"], json!([safe]));
    assert_eq!(
        quick[0]["edit"]["documentChanges"][0]["edits"],
        json!([{"range": safe["range"], "newText": "0.875rem"}])
    );
    let request = json!({
        "textDocument": {"uri": uri}, "range": diags[0]["range"],
        "context": {"diagnostics": [], "only": ["source.fixAll.duxit"]}
    });
    let actions = c.request("textDocument/codeAction", request.clone());
    assert_eq!(actions.as_array().unwrap().len(), 1);
    assert_eq!(
        actions[0]["edit"]["documentChanges"],
        json!([{
            "textDocument": {"uri": uri, "version": 3},
            "edits": [{"range": diags[0]["range"], "newText": "0.875rem"}]
        }])
    );
    c.notify(
        "textDocument/didChange",
        json!({
            "textDocument": {"uri": uri, "version": 4},
            "contentChanges": [{"text": "input { font-size: 0.875rem; }\r\n"}]
        }),
    );
    let remaining = c.diagnostics(&uri);
    assert_eq!(remaining.len(), 1);
    assert!(
        remaining[0]["message"]
            .as_str()
            .unwrap()
            .contains("- 0.875rem\n+ 1rem"),
        "{remaining:?}"
    );
    assert_eq!(c.request("textDocument/codeAction", request), json!([]));
    c.request("shutdown", Value::Null);
    c.notify("exit", Value::Null);
    assert!(c.child.wait().unwrap().success());
}

#[test]
fn generated_inputs_refresh_in_open_documents() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    write(&root, "duxit.json", "{}");
    write(
        &root,
        ".duxit/rules/tokens.md",
        include_str!("../../../docs/examples/generated-tokens.md"),
    );
    let uri = url(&root, "cart.scss");
    let mut c = Client::start(&root, json!({}));
    c.notify(
        "textDocument/didOpen",
        json!({"textDocument":{
            "uri":uri,"languageId":"scss","version":1,"text":"\n.cart { color: var(--app-ink); }"
        }}),
    );
    let diagnostics = c.diagnostics(&uri);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0]["code"], "duxit/missing-input");
    assert_eq!(
        diagnostics[0]["range"]["start"],
        json!({"line":0,"character":0})
    );
    write(&root, "dist/tokens.css", ":root { --app-ink: black; }");
    c.notify("textDocument/didSave", json!({"textDocument":{"uri":uri}}));
    assert!(c.diagnostics(&uri).is_empty());
    std::fs::remove_file(root.join("dist/tokens.css")).unwrap();
    c.notify("textDocument/didSave", json!({"textDocument":{"uri":uri}}));
    assert_eq!(c.diagnostics(&uri)[0]["code"], "duxit/missing-input");
    c.request("shutdown", Value::Null);
    c.notify("exit", Value::Null);
    assert!(c.child.wait().unwrap().success());
}
