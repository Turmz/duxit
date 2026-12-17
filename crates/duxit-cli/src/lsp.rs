//! `duxit lsp`: a Language Server over stdio (PLAN.md decision 9, v1).
//! Editors get duxit's problems as diagnostics while you type, and safe
//! fixes as quick fixes. Positions are UTF-16, the LSP default.

use duxit_core::engine::{EXTENSIONS, Project, find_root};
use duxit_core::policy::Phase;
use duxit_core::{CONFIG_FILE, Error, report};
use lsp_server::{Connection, Message, Notification, Request, Response};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// A safe fix shown as a quick fix: its LSP range and replacement text.
struct Fix {
    range: Value,
    diagnostic: Value,
    text: String,
}

#[derive(Default)]
struct Server {
    /// Open documents: URI → text.
    docs: HashMap<String, String>,
    /// Loaded projects by root; the error text when one does not load.
    projects: HashMap<PathBuf, Result<Project, String>>,
    fixes: HashMap<String, Vec<Fix>>,
}

pub fn run() -> Result<(), Error> {
    let err = |e: &dyn std::fmt::Display| Error::new(format!("lsp: {e}"));
    let (conn, io) = Connection::stdio();
    let (id, _params) = conn.initialize_start().map_err(|e| err(&e))?;
    let caps = json!({
        "capabilities": {
            "textDocumentSync": {"openClose": true, "change": 1, "save": {"includeText": false}},
            "codeActionProvider": {"codeActionKinds": ["quickfix"]},
        },
        "serverInfo": {"name": "duxit", "version": duxit_core::VERSION},
    });
    conn.initialize_finish(id, caps).map_err(|e| err(&e))?;
    let mut server = Server::default();
    for msg in &conn.receiver {
        match msg {
            Message::Request(req) => {
                if conn.handle_shutdown(&req).map_err(|e| err(&e))? {
                    break;
                }
                let resp = server.request(req);
                conn.sender.send(resp.into()).map_err(|e| err(&e))?;
            }
            Message::Notification(n) => {
                for out in server.notification(n) {
                    conn.sender.send(out.into()).map_err(|e| err(&e))?;
                }
            }
            Message::Response(_) => {}
        }
    }
    drop(conn);
    io.join().map_err(|e| err(&e))
}

impl Server {
    fn request(&mut self, req: Request) -> Response {
        match req.method.as_str() {
            "textDocument/codeAction" => {
                let uri = req.params["textDocument"]["uri"].as_str().unwrap_or("");
                let want = &req.params["range"];
                let actions: Vec<Value> = self
                    .fixes
                    .get(uri)
                    .into_iter()
                    .flatten()
                    .filter(|f| overlaps(&f.range, want))
                    .map(|f| {
                        let rule = f.diagnostic["code"].as_str().unwrap_or("duxit");
                        json!({
                            "title": format!("Fix {rule}: replace with `{}`", f.text),
                            "kind": "quickfix",
                            "isPreferred": true,
                            "diagnostics": [f.diagnostic],
                            "edit": {"changes": {uri: [{"range": f.range, "newText": f.text}]}},
                        })
                    })
                    .collect();
                Response::new_ok(req.id, actions)
            }
            _ => Response::new_err(
                req.id,
                lsp_server::ErrorCode::MethodNotFound as i32,
                format!("duxit does not handle {}", req.method),
            ),
        }
    }

    fn notification(&mut self, n: Notification) -> Vec<Notification> {
        let uri = n.params["textDocument"]["uri"]
            .as_str()
            .unwrap_or("")
            .to_string();
        match n.method.as_str() {
            "textDocument/didOpen" => {
                let text = n.params["textDocument"]["text"].as_str().unwrap_or("");
                self.docs.insert(uri.clone(), text.to_string());
                self.check(&uri).into_iter().collect()
            }
            "textDocument/didChange" => {
                // Full sync: the last change holds the whole text.
                if let Some(text) = n.params["contentChanges"]
                    .as_array()
                    .and_then(|c| c.last())
                    .and_then(|c| c["text"].as_str())
                {
                    self.docs.insert(uri.clone(), text.to_string());
                }
                self.check(&uri).into_iter().collect()
            }
            "textDocument/didClose" => {
                self.docs.remove(&uri);
                self.fixes.remove(&uri);
                vec![publish(&uri, Vec::new())]
            }
            // A saved file can change cross-file facts (i18n ids, tokens,
            // rules, duxit.json): load the projects again and check every
            // open file.
            "textDocument/didSave" | "workspace/didChangeWatchedFiles" => {
                self.projects.clear();
                let uris: Vec<String> = self.docs.keys().cloned().collect();
                uris.iter().filter_map(|u| self.check(u)).collect()
            }
            _ => Vec::new(),
        }
    }

    /// Check one open document. `None` when it is not a file duxit checks.
    fn check(&mut self, uri: &str) -> Option<Notification> {
        let text = self.docs.get(uri)?;
        let path = uri_to_path(uri)?;
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !EXTENSIONS.contains(&ext) {
            return None;
        }
        let Ok(root) = find_root(path.parent()?) else {
            return Some(publish(uri, Vec::new()));
        };
        // The root is canonical; the editor's path may go through a link.
        let path = match path.canonicalize() {
            Ok(p) => p,
            Err(_) => path.parent()?.canonicalize().ok()?.join(path.file_name()?),
        };
        let project = self.projects.entry(root.clone()).or_insert_with(|| {
            Project::load(&root)
                .and_then(|mut p| p.load_baseline().map(|()| p))
                .map_err(|e| e.0)
        });
        let project = match project {
            Ok(p) => p,
            Err(e) => {
                // Show a broken duxit.json or rule where you work.
                let d = json!({
                    "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 0}},
                    "severity": 1,
                    "source": "duxit",
                    "message": format!("duxit cannot load {}: {e}", root.join(CONFIG_FILE).display()),
                });
                return Some(publish(uri, vec![d]));
            }
        };
        let rel = project.rel(&path);
        if project.ignore.is_match(&rel) {
            return Some(publish(uri, Vec::new()));
        }
        let outcome =
            match project.check_contents(&[(path, text.as_bytes().to_vec())], Some(Phase::Edit)) {
                Ok(o) => o,
                Err(e) => {
                    eprintln!("duxit: {e}");
                    return Some(publish(uri, Vec::new()));
                }
            };
        let info = report::rule_info(project);
        let mut diagnostics = Vec::new();
        let mut fixes = Vec::new();
        for p in outcome.problems.iter().filter(|p| p.path == rel) {
            let range = json!({"start": position(text, p.start), "end": position(text, p.end)});
            let mut d = json!({
                "range": range,
                "severity": if p.severity == "error" { 1 } else { 2 },
                "code": p.rule,
                "source": "duxit",
                "message": p.message,
            });
            if let Some(href) = info.get(&p.rule).and_then(|i| link(&root, &i.link)) {
                d["codeDescription"] = json!({"href": href});
            }
            if let Some(fix) = &p.fix {
                fixes.push(Fix {
                    range: range.clone(),
                    diagnostic: d.clone(),
                    text: fix.clone(),
                });
            }
            diagnostics.push(d);
        }
        self.fixes.insert(uri.to_string(), fixes);
        Some(publish(uri, diagnostics))
    }
}

fn publish(uri: &str, diagnostics: Vec<Value>) -> Notification {
    Notification::new(
        "textDocument/publishDiagnostics".into(),
        json!({"uri": uri, "diagnostics": diagnostics}),
    )
}

/// LSP position of byte offset `at`: line, and UTF-16 units into the line.
fn position(text: &str, at: usize) -> Value {
    let at = at.min(text.len());
    let before = &text[..at];
    let line = before.matches('\n').count();
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    let character: usize = before[start..].chars().map(char::len_utf16).sum();
    json!({"line": line, "character": character})
}

fn overlaps(a: &Value, b: &Value) -> bool {
    let pos = |v: &Value| {
        (
            v["line"].as_u64().unwrap_or(0),
            v["character"].as_u64().unwrap_or(0),
        )
    };
    pos(&a["start"]) <= pos(&b["end"]) && pos(&b["start"]) <= pos(&a["end"])
}

/// A rule's link as a URI: web links as they are, rule files as `file:`.
fn link(root: &Path, link: &str) -> Option<String> {
    if link.starts_with("http://") || link.starts_with("https://") {
        return Some(link.to_string());
    }
    let path = root.join(link);
    path.is_file().then(|| path_to_uri(&path))
}

fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        match (
            bytes[i],
            bytes.get(i + 1).copied().and_then(hex),
            bytes.get(i + 2).copied().and_then(hex),
        ) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (b, _, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    // shortcut: Unix paths only (`file:///home/...`); Windows paths need
    // their drive letter handled when Windows builds come.
    Some(PathBuf::from(String::from_utf8(out).ok()?))
}

fn path_to_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for b in path.to_string_lossy().bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                uri.push(b as char)
            }
            _ => uri.push_str(&format!("%{b:02X}")),
        }
    }
    uri
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_count_utf16_units() {
        let text = "ab\né😀x";
        assert_eq!(position(text, 0), json!({"line": 0, "character": 0}));
        assert_eq!(position(text, 3), json!({"line": 1, "character": 0}));
        // é is 1 unit, 😀 is 2.
        assert_eq!(position(text, 9), json!({"line": 1, "character": 3}));
    }

    #[test]
    fn uris_and_paths_round_trip() {
        let p = Path::new("/home/a b/ø.ts");
        let uri = path_to_uri(p);
        assert_eq!(uri, "file:///home/a%20b/%C3%B8.ts");
        assert_eq!(uri_to_path(&uri).unwrap(), p);
        assert_eq!(uri_to_path("untitled:Untitled-1"), None);
    }
}
