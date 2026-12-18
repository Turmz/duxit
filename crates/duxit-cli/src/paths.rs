//! How `duxit check` prints file paths in a terminal: relative to the
//! folder you run it in (so `path:line:col` opens on click, as with ESLint),
//! and as terminal hyperlinks where the terminal supports them.

use std::io::IsTerminal;
use std::path::{Component, Path, PathBuf};

/// The function that turns a root-relative path into the printed one.
pub fn shower(root: &Path, cwd: &Path) -> impl Fn(&str) -> String {
    let cwd = cwd.canonicalize().unwrap_or_else(|_| cwd.to_path_buf());
    let root = root.to_path_buf();
    let links = hyperlinks();
    move |rel: &str| {
        let abs = root.join(rel);
        // Join real separators with `/`; a `\` in a Unix file name stays.
        let shown = relative(&cwd, &abs)
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        match links {
            true => link(&abs, &shown),
            false => shown,
        }
    }
}

/// `to` as seen from folder `from` (both absolute), with `..` where needed.
fn relative(from: &Path, to: &Path) -> PathBuf {
    let from: Vec<Component> = from.components().collect();
    let to: Vec<Component> = to.components().collect();
    let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut out = PathBuf::new();
    for _ in common..from.len() {
        out.push("..");
    }
    for c in &to[common..] {
        out.push(c);
    }
    out
}

/// OSC 8 hyperlinks only on a terminal, and not where they would get in the
/// way: VS Code and Cursor already open `path:line:col` at the line, while
/// a `file://` link would open it at the top.
fn hyperlinks() -> bool {
    // shortcut: no links on Windows (`\\?\C:` paths need their own file
    // URL form); add it with Windows builds.
    !cfg!(windows)
        && std::io::stdout().is_terminal()
        && std::env::var_os("NO_COLOR").is_none()
        && std::env::var("TERM_PROGRAM").map_or(true, |t| t != "vscode")
        && std::env::var("TERM").map_or(true, |t| t != "dumb")
}

/// `text` as an OSC 8 link to the file `abs`.
fn link(abs: &Path, text: &str) -> String {
    let mut url = String::from("file://");
    for b in abs.to_string_lossy().bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                url.push(b as char)
            }
            _ => url.push_str(&format!("%{b:02X}")),
        }
    }
    format!("\x1b]8;;{url}\x1b\\{text}\x1b]8;;\x1b\\")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_from_the_current_folder() {
        let r = |from: &str, to: &str| relative(Path::new(from), Path::new(to));
        assert_eq!(r("/p", "/p/src/a.ts"), Path::new("src/a.ts"));
        assert_eq!(
            r("/p/apps/web", "/p/apps/web/src/a.ts"),
            Path::new("src/a.ts")
        );
        assert_eq!(
            r("/p/apps/web", "/p/libs/ui/b.scss"),
            Path::new("../../libs/ui/b.scss")
        );
        // A `\` inside a Unix file name is not a separator.
        let show = shower(Path::new("/p"), Path::new("/p"));
        assert_eq!(show("x/a\\b.scss"), "x/a\\b.scss");
    }

    #[test]
    fn hyperlinks_are_osc_8() {
        assert_eq!(
            link(Path::new("/p/a b.ts"), "a b.ts"),
            "\x1b]8;;file:///p/a%20b.ts\x1b\\a b.ts\x1b]8;;\x1b\\"
        );
    }
}
