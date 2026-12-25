//! Interactive reports. Keep the compact core renderer for hooks and pipes.
use crate::{Format, paths};
use duxit_core::{
    config::Mode,
    engine::{Outcome, Problem},
    report::{RuleInfo, plural},
};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};

pub fn default_format(phase: duxit_core::policy::Phase) -> Format {
    if !automation(phase)
        && std::io::stdout().is_terminal()
        && std::env::var("TERM").as_deref() != Ok("dumb")
    {
        Format::Pretty
    } else {
        Format::Text
    }
}

/// A pseudo-terminal alone is not proof of an interactive user.
pub fn automation(phase: duxit_core::policy::Phase) -> bool {
    use duxit_core::policy::Phase;
    matches!(phase, Phase::Edit | Phase::Done)
        || [
            "CI",
            "CODEX_CI",
            "CODEX_THREAD_ID",
            "CLAUDECODE",
            "CURSOR_AGENT",
            "GITHUB_ACTIONS",
        ]
        .iter()
        .any(|key| std::env::var_os(key).is_some())
}

pub struct Terminal<'a> {
    root: &'a Path,
    cwd: PathBuf,
    width: usize,
    color: bool,
    links: bool,
    editor: Option<&'static str>,
}

impl<'a> Terminal<'a> {
    pub fn new(root: &'a Path, cwd: &Path) -> Self {
        let tty = std::io::stdout().is_terminal()
            && std::env::var("TERM").as_deref() != Ok("dumb")
            && (!cfg!(windows)
                || std::env::var_os("WT_SESSION").is_some()
                || std::env::var_os("TERM_PROGRAM").is_some());
        let editor = match std::env::var("DUXIT_EDITOR")
            // An app started from a terminal inherits its variables. With both VS Code
            // and JetBrains set, nothing tells which one runs: DUXIT_EDITOR decides.
            .or_else(|_| {
                let program = std::env::var("TERM_PROGRAM");
                match std::env::var("TERMINAL_EMULATOR").as_deref() {
                    Ok("JetBrains-JediTerm") if program.as_deref() != Ok("vscode") => {
                        Ok("jetbrains".into())
                    }
                    _ => program,
                }
            })
            .as_deref()
        {
            Ok("jetbrains") => Some("jetbrains"),
            Ok("cursor") => Some("cursor"),
            Ok("vscode")
                if std::env::var_os("CURSOR_TRACE_ID").is_some()
                    && std::env::var_os("DUXIT_EDITOR").is_none() =>
            {
                Some("cursor")
            }
            Ok("vscode") => Some("vscode"),
            _ => None,
        };
        let styled = tty && std::env::var_os("NO_COLOR").is_none();
        Self {
            root,
            cwd: dunce::canonicalize(cwd).unwrap_or_else(|_| cwd.to_owned()),
            width: terminal_size::terminal_size()
                .map_or(100, |(w, _)| usize::from(w.0))
                .clamp(32, 132),
            color: styled,
            links: styled && paths::links_allowed(),
            editor,
        }
    }

    fn paint(&self, style: &str, text: &str) -> String {
        if self.color && !text.is_empty() {
            format!("\x1b[{style}m{text}\x1b[0m")
        } else {
            text.to_owned()
        }
    }

    fn link(&self, url: &str, text: &str) -> String {
        if self.links && !url.chars().any(char::is_control) {
            format!("\x1b]8;;{url}\x1b\\{text}\x1b]8;;\x1b\\")
        } else {
            text.to_owned()
        }
    }

    fn source(&self, rel: &str, line: usize, column: usize, label: &str) -> String {
        let url = paths::file_url(&self.root.join(rel).to_string_lossy(), cfg!(windows));
        let target = match self.editor {
            // JetBrains terminals read `:line` after the path (IJPL-261324).
            Some("jetbrains") => format!("{url}:{line}"),
            Some(editor) if url.starts_with("file:///") => {
                format!("{editor}://file{}:{line}:{column}", &url["file://".len()..])
            }
            _ => url,
        };
        self.link(&target, label)
    }

    fn path(&self, rel: &str) -> String {
        clean(&paths::display_path(&self.cwd, &self.root.join(rel)))
    }

    fn rule_name(&self, id: &str, rule: Option<&RuleInfo>) -> String {
        let label = clean(id);
        match rule
            .filter(|_| self.links)
            .and_then(|r| paths::rule_url(self.root, &r.link))
        {
            Some(url) => self.link(&url, &label),
            None => label,
        }
    }

    fn finding(&self, out: &mut String, p: &Problem, rule: Option<&RuleInfo>, pos_width: usize) {
        let pos = format!("{}:{}", p.line, p.column);
        let location = self.source(
            &p.path,
            p.line,
            p.editor_column,
            &format!("{pos:>pos_width$}"),
        );
        let badge = if p.is_error() {
            self.paint("1;30;101", " ERROR ")
        } else {
            self.paint("1;30;43", " WARN  ")
        };
        let id = clean(&p.rule);
        let name = self.rule_name(&id, rule);
        let baseline = if p.baselined { "  (baseline)" } else { "" };
        let prefix = format!(
            "  {}  {badge}  {}{baseline}",
            self.paint("4;36", &location),
            self.paint("1;35", &name)
        );
        let message = clean(&p.message);
        let fix = match &p.fix {
            Some(value) if value.is_empty() => "  · delete".into(),
            Some(value) if message.contains(&format!("`{value}`")) => "  · fixable".into(),
            Some(value) => format!("  → {}", clean(value)),
            None => String::new(),
        };
        let width = pos_width
            + 15
            + textwrap::core::display_width(&id)
            + baseline.len()
            + textwrap::core::display_width(&message)
            + textwrap::core::display_width(&fix);
        if width <= self.width {
            writeln!(out, "{prefix}  {message}{}", self.paint("32", &fix)).unwrap();
        } else {
            writeln!(out, "{prefix}").unwrap();
            let indent = " ".repeat((pos_width + 4).min(12));
            for line in textwrap::wrap(&message, self.width - indent.len()) {
                writeln!(out, "{indent}{line}").unwrap();
            }
            if !fix.is_empty() {
                for line in textwrap::wrap(
                    fix.trim().trim_start_matches("· "),
                    self.width - indent.len(),
                ) {
                    writeln!(out, "{indent}{}", self.paint("32", &line)).unwrap();
                }
            }
        }
        if let Some(suggestion) = &p.suggestion {
            let [before, after] = suggestion.preview();
            writeln!(
                out,
                "        {}",
                self.paint("1;36", duxit_core::engine::Suggestion::LABEL)
            )
            .unwrap();
            writeln!(out, "        {}", self.paint("31", &before)).unwrap();
            writeln!(out, "        {}", self.paint("32", &after)).unwrap();
        }
    }

    pub fn report(&self, o: &Outcome, rules: &BTreeMap<String, RuleInfo>, cap: usize) -> String {
        let mut out = String::new();
        let mode = match o.mode {
            Mode::Advisory => "advisory",
            Mode::Strict => "strict",
        };
        let phase = o.phase.map_or("ci", |p| p.as_str());
        writeln!(
            out,
            "\n{}  {}  {}",
            self.paint("1;30;46", " DUXIT "),
            self.paint("1", "Check"),
            self.paint("2", &format!("{mode} · {phase}"))
        )
        .unwrap();

        // Apply the global severity-first cap before grouping. Keep files
        // in order of first appearance, with errors above warnings.
        let limit = if cap == 0 { usize::MAX } else { cap };
        let shown = &o.problems[..limit.min(o.problems.len())];
        let mut groups: Vec<Vec<&Problem>> = Vec::new();
        let mut files = BTreeMap::new();
        for p in shown {
            let idx = files.entry(&p.path).or_insert_with(|| {
                groups.push(Vec::new());
                groups.len() - 1
            });
            groups[*idx].push(p);
        }
        let pos_width = shown
            .iter()
            .map(|p| format!("{}:{}", p.line, p.column).len())
            .max()
            .unwrap_or(0);
        for group in groups {
            let first = group[0];
            let path = self.path(&first.path);
            let (directory, file) = path.split_at(path.rfind('/').map_or(0, |i| i + 1));
            let heading = format!(
                "{}{}",
                self.paint("36", directory),
                self.paint("1;4;36", file)
            );
            writeln!(
                out,
                "\n{}",
                self.source(&first.path, first.line, first.editor_column, &heading)
            )
            .unwrap();
            for p in group {
                self.finding(&mut out, p, rules.get(&p.rule), pos_width);
            }
        }

        if shown.len() < o.problems.len() {
            writeln!(
                out,
                "\n  Showing {} of {} findings  ·  {} to see all",
                shown.len(),
                o.problems.len(),
                self.paint("1", "--cap 0")
            )
            .unwrap();
            // The first page may be dominated by a single file or rule.
            let mut counts = BTreeMap::new();
            for p in &o.problems {
                *counts.entry(&p.rule).or_insert(0usize) += 1;
            }
            let mut ranked: Vec<_> = counts.into_iter().collect();
            ranked.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
            writeln!(out, "\n{}", self.paint("1", "Most frequent rules")).unwrap();
            for (id, count) in ranked.into_iter().take(3) {
                let name = self.rule_name(id, rules.get(id));
                writeln!(out, "  {count:>4}  {}", self.paint("35", &name)).unwrap();
            }
        }
        self.notes(&mut out, o, limit);
        self.summary(&mut out, o);
        out
    }

    fn notes(&self, out: &mut String, o: &Outcome, limit: usize) {
        if !o.suppressed.is_empty() {
            writeln!(
                out,
                "\n{}  {}",
                self.paint("1", "Suppressed"),
                o.suppressed.len()
            )
            .unwrap();
            for s in o.suppressed.iter().take(limit) {
                let label = format!("{}:{}:{}", self.path(&s.path), s.line, s.column);
                writeln!(
                    out,
                    "  {}  {}  {}",
                    self.source(&s.path, s.line, s.editor_column, &label),
                    clean(&s.rule),
                    clean(&s.reason)
                )
                .unwrap();
            }
            if o.suppressed.len() > limit {
                writeln!(out, "  … {} more", o.suppressed.len() - limit).unwrap();
            }
        }
        if !o.protected_changes.is_empty() {
            writeln!(
                out,
                "\n{}",
                self.paint("1", "Review changes to rules, config or hooks")
            )
            .unwrap();
            for path in &o.protected_changes {
                writeln!(out, "  {}", self.source(path, 1, 1, &self.path(path))).unwrap();
            }
        }
    }

    fn summary(&self, out: &mut String, o: &Outcome) {
        writeln!(
            out,
            "\n{}",
            self.paint("2", &"─".repeat(self.width.min(76)))
        )
        .unwrap();
        let errors = o.errors();
        let warnings = o.warnings();
        let blocking = o.blocking();
        let status = if blocking > 0 {
            self.paint("1;30;101", " BLOCKED ")
        } else if errors > 0 {
            self.paint("1;31", "ERRORS · non-blocking")
        } else if warnings > 0 {
            self.paint("1;33", "WARNINGS")
        } else if o.not_fully_checked() > 0 {
            self.paint("1;33", "NOT FULLY CHECKED")
        } else {
            self.paint("1;32", "✓ Clean")
        };
        let mut totals = vec![
            self.paint(
                if errors > 0 { "1;31" } else { "2" },
                &plural(errors, "error"),
            ),
            self.paint(
                if warnings > 0 { "1;33" } else { "2" },
                &plural(warnings, "warning"),
            ),
        ];
        if blocking > 0 {
            totals.push(format!("{blocking} blocking"));
        }
        if o.baselined() > 0 {
            totals.push(format!("{} baselined", o.baselined()));
        }
        totals.push(format!("{} checked", plural(o.files, "file")));
        if self.width < 80 {
            writeln!(out, "{status}").unwrap();
            for pair in totals.chunks(2) {
                writeln!(out, "  {}", pair.join("  ·  ")).unwrap();
            }
        } else {
            writeln!(out, "{status}  {}", totals.join("  ·  ")).unwrap();
        }
        if let Some(note) = duxit_core::report::not_fully_checked(o) {
            writeln!(out, "{}", self.paint("1;33", &note)).unwrap();
        }
        let fixes = o.problems.iter().filter(|p| p.fix.is_some()).count();
        if fixes > 0 {
            writeln!(
                out,
                "{}  {}",
                self.paint("1;32", "Rerun the same check with --fix"),
                if fixes == 1 {
                    "1 safe fix available".into()
                } else {
                    format!("{fixes} safe fixes available")
                }
            )
            .unwrap();
        }
        if let Some(first) = o.problems.first() {
            writeln!(
                out,
                "{}  {}",
                self.paint("2", "Explain a rule"),
                self.paint("1", &format!("duxit explain {}", clean(&first.rule)))
            )
            .unwrap();
        }
    }
}

// Report content can include source text and paths supplied by a repository.
pub(crate) fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg(unix)]
    fn editor_links_include_exact_location() {
        let mut ui = Terminal {
            root: Path::new("/work/my app"),
            cwd: PathBuf::from("/work/my app/src"),
            width: 80,
            color: true,
            links: true,
            editor: Some("vscode"),
        };
        let rel = "src/café #1.scss";
        assert_eq!(ui.path(rel), "café #1.scss");
        assert_eq!(
            ui.source(rel, 17, 11, "17:11"),
            "\x1b]8;;vscode://file/work/my%20app/src/caf%C3%A9%20%231.scss:17:11\x1b\\17:11\x1b]8;;\x1b\\"
        );
        ui.editor = Some("cursor");
        assert!(ui.source(rel, 17, 11, "17:11").contains("cursor://file/"));
        ui.editor = Some("jetbrains");
        assert!(
            ui.source(rel, 17, 11, "17:11")
                .contains("file:///work/my%20app/src/caf%C3%A9%20%231.scss:17\x1b")
        );
        ui.editor = None;
        assert!(ui.source(rel, 17, 11, "17:11").contains("file:///work/"));
        ui.links = false;
        assert_eq!(ui.source(rel, 17, 11, "17:11"), "17:11");
    }

    #[test]
    fn report_content_cannot_inject_terminal_controls() {
        assert!(!clean("file\x1b]8;;bad\x07\n").chars().any(char::is_control));
    }
}
