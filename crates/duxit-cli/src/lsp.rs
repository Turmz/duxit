//! `duxit lsp`: a Language Server over stdio (PLAN.md decision 9, v1).
//! Editors get duxit's problems as diagnostics while you type, and safe
//! fixes as quick fixes. Positions are UTF-16, the LSP default.

use duxit_core::engine::{EXTENSIONS, Project, find_root};
use duxit_core::policy::Phase;
use duxit_core::{CONFIG_FILE, Error, report};
use lsp_server::{Connection, Message, Notification, Request, RequestId, Response};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;

/// Files that change what the rules are, so the project loads again. Other
/// files (token sources, translations) are re-read by the index when their
/// time or size changes.
const WATCHED: &[&str] = &[
    "**/duxit.json",
    "**/.duxit/rules/**",
    "**/.duxit/baseline.json",
    "**/*.xlf",
];

const FIX_ALL: &str = "source.fixAll.duxit";

/// A safe fix for the document version it came from.
struct Fix {
    range: Value,
    diagnostic: Value,
    text: String,
    version: Value,
}

struct Doc {
    text: String,
    version: Value,
}

#[derive(Default)]
struct Server {
    docs: HashMap<String, Doc>,
    /// Loaded projects by root; the error text when one does not load.
    projects: HashMap<PathBuf, Result<Project, String>>,
    fixes: HashMap<String, Vec<Fix>>,
    /// The client applies edits only to the document version they name.
    versioned_edits: bool,
}

pub fn run() -> Result<(), Error> {
    let err = |e: &dyn std::fmt::Display| Error::new(format!("lsp: {e}"));
    let (conn, io) = Connection::stdio();
    let (id, params) = conn.initialize_start().map_err(|e| err(&e))?;
    let caps = &params["capabilities"];
    let result = json!({
        "capabilities": {
            "textDocumentSync": {"openClose": true, "change": 1, "save": {"includeText": false}},
            "codeActionProvider": {"codeActionKinds": ["quickfix", FIX_ALL]},
        },
        "serverInfo": {"name": "duxit", "version": duxit_core::VERSION},
    });
    conn.initialize_finish(id, result).map_err(|e| err(&e))?;
    // Editors send no saves for duxit.json or rule files (they are not
    // duxit's languages): ask the editor to watch them.
    if caps["workspace"]["didChangeWatchedFiles"]["dynamicRegistration"] == true {
        let watchers: Vec<Value> = WATCHED.iter().map(|g| json!({"globPattern": g})).collect();
        let req = Request::new(
            RequestId::from("duxit-watch".to_string()),
            "client/registerCapability".into(),
            json!({"registrations": [{
                "id": "duxit-watch",
                "method": "workspace/didChangeWatchedFiles",
                "registerOptions": {"watchers": watchers},
            }]}),
        );
        conn.sender.send(req.into()).map_err(|e| err(&e))?;
    }
    let mut server = Server {
        versioned_edits: caps["workspace"]["workspaceEdit"]["documentChanges"] == true,
        ..Server::default()
    };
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
    fn workspace_edit(&self, uri: &str, fixes: &[&Fix]) -> Value {
        let edits: Vec<_> = fixes
            .iter()
            .map(|f| json!({"range": f.range, "newText": f.text}))
            .collect();
        if self.versioned_edits {
            json!({"documentChanges": [{
                "textDocument": {"uri": uri, "version": fixes[0].version},
                "edits": edits,
            }]})
        } else {
            json!({"changes": {uri: edits}})
        }
    }

    fn request(&mut self, req: Request) -> Response {
        match req.method.as_str() {
            "textDocument/codeAction" => {
                let uri = req.params["textDocument"]["uri"].as_str().unwrap_or("");
                let want = &req.params["range"];
                let only = req.params["context"]["only"].as_array();
                let fixes = self.fixes.get(uri).map(Vec::as_slice).unwrap_or_default();
                let mut actions = Vec::new();
                if only.is_none_or(|kinds| kinds.iter().any(|k| k == "" || k == "quickfix")) {
                    for f in fixes.iter().filter(|f| overlaps(&f.range, want)) {
                        let rule = f.diagnostic["code"].as_str().unwrap_or("duxit");
                        actions.push(json!({
                            "title": format!("Fix {rule}: replace with `{}`", f.text),
                            "kind": "quickfix",
                            "isPreferred": true,
                            "diagnostics": [f.diagnostic],
                            "edit": self.workspace_edit(uri, &[f]),
                        }));
                    }
                }
                // Source actions are opt-in and cover the entire document.
                if only.is_some_and(|kinds| {
                    kinds.iter().any(|k| {
                        matches!(k.as_str(), Some("" | "source" | "source.fixAll" | FIX_ALL))
                    })
                }) && !fixes.is_empty()
                {
                    actions.push(json!({
                        "title": "Fix all safe Duxit problems",
                        "kind": FIX_ALL,
                        "edit": self.workspace_edit(uri, &compatible_fixes(fixes)),
                    }));
                }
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
        let doc = &n.params["textDocument"];
        let uri = doc["uri"].as_str().unwrap_or("").to_string();
        match n.method.as_str() {
            "textDocument/didOpen" => {
                let text = doc["text"].as_str().unwrap_or("").to_string();
                let version = doc["version"].clone();
                self.docs.insert(uri.clone(), Doc { text, version });
                self.check(&uri).into_iter().collect()
            }
            "textDocument/didChange" => {
                // Full sync: the last change holds the whole text.
                if let Some(text) = n.params["contentChanges"]
                    .as_array()
                    .and_then(|c| c.last())
                    .and_then(|c| c["text"].as_str())
                {
                    let version = doc["version"].clone();
                    let text = text.to_string();
                    self.docs.insert(uri.clone(), Doc { text, version });
                }
                self.check(&uri).into_iter().collect()
            }
            "textDocument/didClose" => {
                self.docs.remove(&uri);
                self.fixes.remove(&uri);
                vec![publish(&uri, Vec::new())]
            }
            // A save can change cross-file facts (token sources): check
            // every open file again. Only rule and config files load the
            // projects again.
            "textDocument/didSave" => {
                if watched(&uri) {
                    self.projects.clear();
                }
                self.check_all()
            }
            "workspace/didChangeWatchedFiles" => {
                self.projects.clear();
                self.check_all()
            }
            _ => Vec::new(),
        }
    }

    fn check_all(&mut self) -> Vec<Notification> {
        let uris: Vec<String> = self.docs.keys().cloned().collect();
        uris.iter().filter_map(|u| self.check(u)).collect()
    }

    /// Check one open document. `None` when it is not a file duxit checks.
    fn check(&mut self, uri: &str) -> Option<Notification> {
        let path = uri_to_path(uri)?;
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !EXTENSIONS.contains(&ext) {
            return None;
        }
        // Every way out below starts from no fixes: an old one would edit
        // text that has moved.
        self.fixes.remove(uri);
        let doc = self.docs.get(uri)?;
        let Ok(root) = find_root(path.parent()?) else {
            return Some(publish(uri, Vec::new()));
        };
        // The root is canonical; the editor's path may go through a link.
        let path = match dunce::canonicalize(&path) {
            Ok(p) => p,
            Err(_) => dunce::canonicalize(path.parent()?)
                .ok()?
                .join(path.file_name()?),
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
        let outcome = match project
            .check_contents(&[(path, doc.text.as_bytes().to_vec())], Some(Phase::Edit))
        {
            Ok(o) => o,
            Err(e) => {
                eprintln!("duxit: {e}");
                return Some(publish(uri, Vec::new()));
            }
        };
        let info = report::rule_info(project);
        let lines = Lines::new(&doc.text);
        let mut diagnostics = Vec::new();
        let mut fixes = Vec::new();
        for p in outcome
            .problems
            .iter()
            .filter(|p| p.path == rel || p.rule == duxit_core::builtin::MISSING_INPUT_RULE)
        {
            let range = json!({"start": lines.position(p.start), "end": lines.position(p.end)});
            // Suggestions are diagnostic text only. Never add them to the
            // cache that supplies quick fixes and source.fixAll.
            let preview = p.suggestion.as_ref().map(|suggestion| {
                let before = preview_side(&suggestion.original);
                let after = preview_side(&suggestion.replacement);
                format!(
                    "{}\n{}\n- {before}\n+ {after}",
                    p.message,
                    duxit_core::engine::Suggestion::LABEL
                )
            });
            let mut d = json!({
                "range": range,
                "severity": if p.severity == "error" { 1 } else { 2 },
                "code": p.rule,
                "source": "duxit",
                "message": preview.as_deref().unwrap_or(&p.message),
            });
            if let Some(href) = info
                .get(&p.rule)
                .and_then(|i| crate::paths::rule_url(&root, &i.link))
            {
                d["codeDescription"] = json!({"href": href});
            }
            if let Some(fix) = &p.fix {
                fixes.push(Fix {
                    range: range.clone(),
                    diagnostic: d.clone(),
                    text: fix.clone(),
                    version: doc.version.clone(),
                });
            }
            diagnostics.push(d);
        }
        self.fixes.insert(uri.to_string(), fixes);
        Some(publish(uri, diagnostics))
    }
}

// Bound the work as well as the payload for whole-file suggestions.
// Stop before an escape that would straddle the limit.
fn preview_side(text: &str) -> String {
    let mut remaining = 120;
    let mut out = String::new();
    for c in text.chars() {
        let escaped = c.escape_debug();
        if escaped.len() > remaining {
            out.push_str("… [truncated]");
            break;
        }
        remaining -= escaped.len();
        out.extend(escaped);
    }
    out
}

fn publish(uri: &str, diagnostics: Vec<Value>) -> Notification {
    Notification::new(
        "textDocument/publishDiagnostics".into(),
        json!({"uri": uri, "diagnostics": diagnostics}),
    )
}

/// A saved file that changes the rules: one of [`WATCHED`].
fn watched(uri: &str) -> bool {
    uri.ends_with("/duxit.json")
        || uri.contains("/.duxit/rules/")
        || uri.ends_with("/.duxit/baseline.json")
        || uri.ends_with(".xlf")
}

/// Line starts of a text, for LSP positions. `\n`, `\r\n` and a lone `\r`
/// each end a line, as LSP counts them.
struct Lines<'a> {
    text: &'a str,
    starts: Vec<usize>,
}

impl<'a> Lines<'a> {
    fn new(text: &'a str) -> Self {
        let b = text.as_bytes();
        let mut starts = vec![0];
        for (i, &c) in b.iter().enumerate() {
            if c == b'\n' || (c == b'\r' && b.get(i + 1) != Some(&b'\n')) {
                starts.push(i + 1);
            }
        }
        Self { text, starts }
    }

    /// LSP position of byte offset `at`: line, and UTF-16 units into it.
    fn position(&self, at: usize) -> Value {
        let mut at = at.min(self.text.len());
        // A bad offset must not crash the server.
        while !self.text.is_char_boundary(at) {
            at -= 1;
        }
        let line = self.starts.partition_point(|&s| s <= at) - 1;
        let start = self.starts[line];
        let character: usize = self.text[start..at].chars().map(char::len_utf16).sum();
        json!({"line": line, "character": character})
    }
}

fn pos(v: &Value) -> (u64, u64) {
    (
        v["line"].as_u64().unwrap_or(0),
        v["character"].as_u64().unwrap_or(0),
    )
}

// Match Project::apply_fixes: start at the end and skip overlapping edits.
// Individual quick fixes remain available even when they conflict.
fn compatible_fixes(fixes: &[Fix]) -> Vec<&Fix> {
    let mut sorted: Vec<_> = fixes.iter().collect();
    sorted.sort_by_key(|f| std::cmp::Reverse((pos(&f.range["start"]), pos(&f.range["end"]))));
    let mut limit = (u64::MAX, u64::MAX);
    sorted.retain(|f| {
        if pos(&f.range["end"]) > limit {
            return false;
        }
        limit = pos(&f.range["start"]);
        true
    });
    sorted
}

fn overlaps(a: &Value, b: &Value) -> bool {
    pos(&a["start"]) <= pos(&b["end"]) && pos(&b["start"]) <= pos(&a["end"])
}

fn uri_to_path(uri: &str) -> Option<PathBuf> {
    crate::paths::url_path(uri, cfg!(windows)).map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_limits_escaped_text_without_splitting_characters() {
        let full = "😃".repeat(120);
        assert_eq!(preview_side(&full), full);
        assert_eq!(
            preview_side(&format!("{full}x")),
            format!("{full}… [truncated]")
        );
        let prefix = "a".repeat(119);
        assert_eq!(
            preview_side(&format!("{prefix}\n")),
            format!("{prefix}… [truncated]")
        );
    }

    #[test]
    fn fix_all_skips_conflicts_but_keeps_adjacent_edits() {
        let fix = |start, end, text: &str| Fix {
            range: json!({"start":{"line":0,"character":start},"end":{"line":0,"character":end}}),
            diagnostic: Value::Null,
            text: text.to_owned(),
            version: json!(1),
        };
        let fixes = [
            fix(0, 3, "adjacent"),
            fix(2, 5, "overlapping"),
            fix(3, 5, "shorter"),
            fix(3, 6, "first"),
            fix(3, 6, "second"),
        ];
        let edits = compatible_fixes(&fixes);
        assert_eq!(
            edits.iter().map(|f| f.text.as_str()).collect::<Vec<_>>(),
            ["first", "adjacent"]
        );
    }

    #[test]
    fn positions_count_utf16_units_and_every_line_break() {
        let text = "ab\né😀x";
        let l = Lines::new(text);
        assert_eq!(l.position(0), json!({"line": 0, "character": 0}));
        assert_eq!(l.position(3), json!({"line": 1, "character": 0}));
        // é is 1 unit, 😀 is 2.
        assert_eq!(l.position(9), json!({"line": 1, "character": 3}));
        // Inside 😀 (not a char boundary): back to its start, no panic.
        assert_eq!(l.position(7), json!({"line": 1, "character": 1}));
        assert_eq!(l.position(99), json!({"line": 1, "character": 4}));
        // A lone \r ends a line; \r\n counts once.
        let l = Lines::new("a\rb\r\nc\nd");
        assert_eq!(l.position(2), json!({"line": 1, "character": 0}));
        assert_eq!(l.position(5), json!({"line": 2, "character": 0}));
        assert_eq!(l.position(7), json!({"line": 3, "character": 0}));
    }

    #[test]
    fn uris_and_paths_round_trip() {
        use crate::paths::{file_url, url_path};
        let p = "/home/a b/ø.ts";
        let uri = file_url(p, false);
        assert_eq!(uri, "file:///home/a%20b/%C3%B8.ts");
        assert_eq!(url_path(&uri, false).unwrap(), p);
        assert_eq!(
            url_path("file://localhost/x/a.ts", false).unwrap(),
            "/x/a.ts"
        );
        assert_eq!(uri_to_path("untitled:Untitled-1"), None);
    }

    #[test]
    fn windows_uris_and_paths() {
        use crate::paths::{file_url, url_path};
        // VS Code sends a lower-case drive with an encoded colon.
        let p = url_path("file:///c%3A/Users/a%20b/x.ts", true).unwrap();
        assert_eq!(p, r"c:\Users\a b\x.ts");
        assert_eq!(
            file_url(r"C:\Users\a b\x.ts", true),
            "file:///C:/Users/a%20b/x.ts"
        );
        assert_eq!(
            url_path("file:///C:/Users/a%20b/x.ts", true).unwrap(),
            r"C:\Users\a b\x.ts"
        );
        // A network share keeps its server name as the URL host.
        assert_eq!(file_url(r"\\srv\share\x.ts", true), "file://srv/share/x.ts");
        assert_eq!(
            url_path("file://srv/share/x.ts", true).unwrap(),
            r"\\srv\share\x.ts"
        );
    }

    #[test]
    fn only_rule_and_config_saves_reload() {
        assert!(watched("file:///p/duxit.json"));
        assert!(watched("file:///p/.duxit/rules/x.md"));
        assert!(watched("file:///p/src/locale/messages.da.xlf"));
        assert!(!watched("file:///p/src/a.scss"));
        assert!(!watched("file:///p/.duxit/cache/index.json"));
    }
}
