//! How `duxit check` prints file paths in a terminal: relative to the
//! folder you run it in (so `path:line:col` opens on click, as with ESLint),
//! and as terminal hyperlinks where the terminal supports them.

use std::io::IsTerminal;
use std::path::{Component, Path, PathBuf};

/// The function that turns a root-relative path into the printed one.
pub fn shower(root: &Path, cwd: &Path, automation: bool) -> impl Fn(&str) -> String {
    let cwd = dunce::canonicalize(cwd).unwrap_or_else(|_| cwd.to_path_buf());
    let root = root.to_path_buf();
    let links = !automation && hyperlinks();
    move |rel: &str| {
        let abs = root.join(rel);
        let shown = display_path(&cwd, &abs);
        match links {
            true => link(&abs, &shown),
            false => shown,
        }
    }
}

// Join real separators with `/`; a backslash in a Unix file name stays.
pub fn display_path(cwd: &Path, abs: &Path) -> String {
    relative(cwd, abs)
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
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

/// Local file URIs cannot address files on a remote editor host.
pub fn links_allowed() -> bool {
    let editor = std::env::var("DUXIT_EDITOR");
    // VS Code can set its IPC hook locally too. Allow an explicit local
    // editor choice when this is the only indication of a remote session.
    let explicit = matches!(editor.as_deref(), Ok("vscode" | "cursor" | "jetbrains"));
    editor.as_deref() != Ok("off")
        && (explicit || std::env::var_os("VSCODE_IPC_HOOK_CLI").is_none())
        && ![
            "SSH_CONNECTION",
            "SSH_TTY",
            "REMOTE_CONTAINERS",
            "REMOTE_CONTAINERS_IPC",
            "WSL_DISTRO_NAME",
            "VSCODE_REMOTE_NAME",
        ]
        .iter()
        .any(|key| std::env::var_os(key).is_some())
}

/// OSC 8 hyperlinks only on a terminal, and not where they would get in the
/// way: VS Code and Cursor already open `path:line:col` at the line, while
/// a `file://` link would open it at the top.
fn hyperlinks() -> bool {
    // On Windows only in Windows Terminal: the old console prints the
    // escape codes as text.
    (!cfg!(windows) || std::env::var_os("WT_SESSION").is_some())
        && links_allowed()
        && std::io::stdout().is_terminal()
        && std::env::var_os("NO_COLOR").is_none()
        && std::env::var("TERM_PROGRAM").map_or(true, |t| t != "vscode")
        && std::env::var("TERM").map_or(true, |t| t != "dumb")
}

/// `text` as an OSC 8 link to the file `abs`.
fn link(abs: &Path, text: &str) -> String {
    let url = file_url(&abs.to_string_lossy(), cfg!(windows));
    format!("\x1b]8;;{url}\x1b\\{text}\x1b]8;;\x1b\\")
}

/// A `file://` URL for the absolute path `path`. On Windows, `C:\x` gives
/// `file:///C:/x` and `\\srv\share` gives `file://srv/share`.
pub fn file_url(path: &str, windows: bool) -> String {
    let path = if windows {
        path.replace('\\', "/")
    } else {
        path.to_string()
    };
    let path = match path.strip_prefix("//") {
        Some(share) if windows => share.to_string(),
        _ if windows => format!("/{path}"),
        _ => path,
    };
    let mut url = String::from("file://");
    for b in path.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' | b':' => {
                url.push(b as char)
            }
            _ => url.push_str(&format!("%{b:02X}")),
        }
    }
    url
}

/// A rule's link as a URI: web links as they are, built-in rules on
/// GitHub, the project's rule files as `file:`.
pub fn rule_url(root: &Path, link: &str) -> Option<String> {
    if link.starts_with("http://") || link.starts_with("https://") {
        return Some(link.to_string());
    }
    if let Some(url) = duxit_core::plugins::url(link) {
        return Some(url);
    }
    let path = root.join(link);
    path.is_file()
        .then(|| file_url(&path.to_string_lossy(), cfg!(windows)))
}

/// The path of a `file://` URL, or `None` for another scheme.
pub fn url_path(uri: &str, windows: bool) -> Option<String> {
    let rest = uri
        .strip_prefix("file://localhost")
        .or_else(|| uri.strip_prefix("file://"))?;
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
    let path = String::from_utf8(out).ok()?;
    if !windows {
        return Some(path);
    }
    let path = match path.strip_prefix('/') {
        // `/C:/x`: a drive.
        Some(p) if p.as_bytes().get(1) == Some(&b':') => p.to_string(),
        Some(_) => path,
        // `srv/share`: the URL had a host, so a network share.
        None => format!("//{path}"),
    };
    Some(path.replace('/', "\\"))
}

/// GitHub Actions annotations, one per problem, then the summary. File
/// paths are from the repository (`GITHUB_WORKSPACE`), so they also work
/// when duxit runs in a subfolder of it.
pub fn github(outcome: &duxit_core::engine::Outcome, root: &Path, cwd: &Path) -> String {
    let base =
        std::env::var_os("GITHUB_WORKSPACE").map_or_else(|| cwd.to_path_buf(), PathBuf::from);
    let base = dunce::canonicalize(&base).unwrap_or(base);
    let mut out = String::new();
    for p in &outcome.problems {
        let file = relative(&base, &root.join(&p.path))
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        out.push_str(&format!(
            "::{} file={},line={},col={},endLine={},endColumn={},title={}::{}\n",
            if p.severity == "error" {
                "error"
            } else {
                "warning"
            },
            escape_property(&file),
            p.line,
            p.column,
            p.end_line,
            p.end_column,
            escape_property(&p.rule),
            escape_data(&p.message),
        ));
    }
    out.push_str(&duxit_core::report::summary_line(outcome));
    out
}

/// The GitHub warning for changed rule, config and hook files. Names come
/// from git and may hold a newline: escaped, they cannot start a command.
pub fn github_warning(list: &[String]) -> String {
    format!(
        "::warning title=duxit::{}\n",
        escape_data(&format!(
            "Rules, config or agent hooks changed: {}",
            list.join(", ")
        ))
    )
}

/// Workflow command escaping (as in `@actions/core`).
fn escape_data(s: &str) -> String {
    s.replace('%', "%25")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
}

fn escape_property(s: &str) -> String {
    escape_data(s).replace(':', "%3A").replace(',', "%2C")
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
        if cfg!(unix) {
            let show = shower(Path::new("/p"), Path::new("/p"), false);
            assert_eq!(show("x/a\\b.scss"), "x/a\\b.scss");
        }
    }

    #[test]
    fn github_warning_is_one_line() {
        let w = github_warning(&["a\n::error::x/duxit.json".into(), "b%0Ac/duxit.json".into()]);
        assert_eq!(
            w,
            "::warning title=duxit::Rules, config or agent hooks changed: a%0A::error::x/duxit.json, b%250Ac/duxit.json\n"
        );
        assert_eq!(w.lines().count(), 1);
    }

    #[test]
    fn github_escaping() {
        assert_eq!(escape_data("50% a\nb"), "50%25 a%0Ab");
        assert_eq!(escape_property("a:b,c"), "a%3Ab%2Cc");
    }

    #[test]
    #[cfg(unix)] // Windows forms: lsp::tests::windows_uris_and_paths.
    fn hyperlinks_are_osc_8() {
        assert_eq!(
            link(Path::new("/p/a b.ts"), "a b.ts"),
            "\x1b]8;;file:///p/a%20b.ts\x1b\\a b.ts\x1b]8;;\x1b\\"
        );
    }
}
