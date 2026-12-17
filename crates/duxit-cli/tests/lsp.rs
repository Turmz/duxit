//! `duxit lsp` over real stdio, as an editor runs it.

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

struct Client {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: i64,
}

impl Client {
    fn start(root: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_duxit"))
            .arg("lsp")
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let mut c = Client {
            child,
            stdin,
            stdout,
            next_id: 0,
        };
        let uri = format!("file://{}", root.display());
        let init = c.request(
            "initialize",
            json!({"processId": null, "rootUri": uri, "capabilities": {}}),
        );
        assert_eq!(init["serverInfo"]["name"], "duxit");
        c.notify("initialized", json!({}));
        c
    }

    fn send(&mut self, msg: Value) {
        let body = msg.to_string();
        write!(self.stdin, "Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        self.stdin.flush().unwrap();
    }

    fn read(&mut self) -> Value {
        let mut len = 0;
        loop {
            let mut line = String::new();
            assert!(
                self.stdout.read_line(&mut line).unwrap() > 0,
                "server closed"
            );
            let line = line.trim_end();
            if line.is_empty() {
                break;
            }
            if let Some(n) = line.strip_prefix("Content-Length: ") {
                len = n.parse().unwrap();
            }
        }
        let mut body = vec![0; len];
        self.stdout.read_exact(&mut body).unwrap();
        serde_json::from_slice(&body).unwrap()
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
        r#"{"plugins": ["@duxit/angular"], "ignore": ["gen/**"]}"#,
    );
    // Non-ASCII before the problem: UTF-16 and byte columns differ.
    let text = "/* é😀 */ .a { padding: 24px; }\n";
    write(&root, "a.scss", text);
    write(&root, "gen/b.scss", text);
    let uri = format!("file://{}/a.scss", root.display());
    let mut c = Client::start(&root);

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

    let actions = c.request(
        "textDocument/codeAction",
        json!({"textDocument": {"uri": uri}, "range": d["range"], "context": {"diagnostics": [d]}}),
    );
    let edit = &actions[0]["edit"]["changes"][&uri][0];
    assert_eq!(actions[0]["kind"], "quickfix");
    assert_eq!(edit["range"], d["range"]);
    assert_eq!(edit["newText"], "1.5rem");

    // Typing: the unsaved text is checked, not the file on disk.
    c.notify(
        "textDocument/didChange",
        json!({"textDocument": {"uri": uri, "version": 2}, "contentChanges": [{"text": ".a { padding: 1.5rem; }\n"}]}),
    );
    assert_eq!(c.diagnostics(&uri), Vec::<Value>::new());

    // `ignore` in duxit.json applies in the editor too.
    let ignored = format!("file://{}/gen/b.scss", root.display());
    c.notify(
        "textDocument/didOpen",
        json!({"textDocument": {"uri": ignored, "languageId": "scss", "version": 1, "text": text}}),
    );
    assert_eq!(c.diagnostics(&ignored), Vec::<Value>::new());

    // A broken duxit.json shows up in the editor after a save.
    write(&root, "duxit.json", "{ not json");
    c.notify(
        "textDocument/didSave",
        json!({"textDocument": {"uri": uri}}),
    );
    let diags = c.diagnostics(&uri);
    assert!(
        diags[0]["message"]
            .as_str()
            .unwrap()
            .contains("duxit cannot load"),
        "{diags:?}"
    );

    assert_eq!(c.request("shutdown", Value::Null), Value::Null);
    c.notify("exit", Value::Null);
    assert!(c.child.wait().unwrap().success());
}
