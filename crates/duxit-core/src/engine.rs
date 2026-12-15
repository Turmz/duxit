//! Checking files: find the project, load config and rules, parse each file
//! once, run every rule that applies, and collect problems.

use crate::config::{Config, SeverityOverride};
use crate::lines::LineIndex;
use crate::pattern::Pattern;
use crate::rule::{self, Rule, Severity};
use crate::{CONFIG_FILE, Error, RULES_DIR, Result};
use duxit_parsers::{template, typescript};
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// Rule id of the warning duxit gives when a file has a syntax error.
pub const SYNTAX_ERROR_RULE: &str = "duxit/syntax-error";

/// Extensions duxit checks when it walks a folder.
pub const EXTENSIONS: &[&str] = &["html", "ts"];

/// One problem in one file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub rule: String,
    pub severity: &'static str,
    /// Path relative to the project root, with `/`.
    pub path: String,
    pub line: usize,
    pub column: usize,
    pub end_line: usize,
    pub end_column: usize,
    pub message: String,
}

impl Problem {
    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error.as_str()
    }
}

/// A rule ready to run: globs compiled and settings from `duxit.json` applied.
#[derive(Debug)]
pub struct ActiveRule {
    pub rule: Rule,
    pub severity: Severity,
    files: GlobSet,
    ignore: GlobSet,
}

impl ActiveRule {
    /// `extra_ignore` comes from `duxit.json`.
    pub fn new(rule: Rule, severity: Severity, extra_ignore: &[String]) -> Result<Self> {
        let what = rule
            .path
            .as_ref()
            .map_or(rule.id.clone(), |p| p.display().to_string());
        let files = globs(&rule.files, &what)?;
        let ignore_list: Vec<String> = rule.ignore.iter().chain(extra_ignore).cloned().collect();
        let ignore = globs(&ignore_list, &what)?;
        Ok(Self {
            rule,
            severity,
            files,
            ignore,
        })
    }

    pub fn applies_to(&self, rel: &str) -> bool {
        self.files.is_match(rel) && !self.ignore.is_match(rel)
    }
}

fn globs(patterns: &[String], what: &str) -> Result<GlobSet> {
    let mut b = GlobSetBuilder::new();
    for p in patterns {
        let glob = GlobBuilder::new(p)
            .literal_separator(true)
            .build()
            .map_err(|e| Error::new(format!("{what}: bad glob `{p}`: {e}")))?;
        b.add(glob);
    }
    b.build().map_err(|e| Error::new(format!("{what}: {e}")))
}

/// How syntax errors are reported: the `duxit/syntax-error` entry in
/// `duxit.json` (`severity`, `ignore`). Default: warning everywhere.
#[derive(Debug)]
pub struct SyntaxSetting {
    /// `None` when the entry has `"severity": "off"`.
    pub severity: Option<Severity>,
    ignore: GlobSet,
}

impl Default for SyntaxSetting {
    fn default() -> Self {
        Self {
            severity: Some(Severity::Warning),
            ignore: GlobSet::empty(),
        }
    }
}

impl SyntaxSetting {
    /// The severity for a file, or `None` if syntax errors are off there.
    pub fn for_file(&self, rel: &str) -> Option<Severity> {
        self.severity.filter(|_| !self.ignore.is_match(rel))
    }
}

/// A loaded project.
#[derive(Debug)]
pub struct Project {
    pub root: PathBuf,
    pub config: Config,
    pub rules: Vec<ActiveRule>,
    pub syntax: SyntaxSetting,
    /// Non-fatal notes for stderr (unknown rule ids in `duxit.json`, ...).
    pub notes: Vec<String>,
}

/// The result of a check run.
#[derive(Debug, Default, Serialize)]
pub struct Outcome {
    pub problems: Vec<Problem>,
    pub files: usize,
}

impl Outcome {
    pub fn errors(&self) -> usize {
        self.problems.iter().filter(|p| p.is_error()).count()
    }

    pub fn warnings(&self) -> usize {
        self.problems.len() - self.errors()
    }
}

/// The nearest folder at or above `start` that has a `duxit.json`.
pub fn find_root(start: &Path) -> Result<PathBuf> {
    let start = start
        .canonicalize()
        .map_err(|e| Error::new(format!("{}: {e}", start.display())))?;
    start
        .ancestors()
        .find(|d| d.join(CONFIG_FILE).is_file())
        .map(Path::to_path_buf)
        .ok_or_else(|| {
            Error::new(format!(
                "no {CONFIG_FILE} found in {} or any parent folder (run `duxit init`)",
                start.display()
            ))
        })
}

impl Project {
    /// Load `duxit.json` and every rule in `.duxit/rules/`. Any broken rule
    /// is an error.
    pub fn load(root: &Path) -> Result<Self> {
        let config = Config::load(&root.join(CONFIG_FILE))?;
        let mut rules = Vec::new();
        for (_, r) in rule::load_dir(&root.join(RULES_DIR))? {
            rules.push(r?);
        }
        Self::new(root.to_path_buf(), config, rules)
    }

    pub fn new(root: PathBuf, config: Config, rules: Vec<Rule>) -> Result<Self> {
        let mut notes = Vec::new();
        if !config.packs.is_empty() {
            notes.push(format!(
                "{CONFIG_FILE}: `packs` are not loaded yet; ignored"
            ));
        }
        for id in config.rules.keys() {
            if id != SYNTAX_ERROR_RULE && !rules.iter().any(|r| &r.id == id) {
                notes.push(format!(
                    "{CONFIG_FILE}: rule `{id}` is not loaded; its settings are ignored"
                ));
            }
        }
        let mut seen = std::collections::BTreeMap::new();
        for r in &rules {
            if let Some(other) = seen.insert(r.id.clone(), r.path.clone()) {
                return Err(Error::new(format!(
                    "rule id `{}` is defined twice ({} and {})",
                    r.id,
                    other.map_or("?".into(), |p| p.display().to_string()),
                    r.path
                        .as_ref()
                        .map_or("?".into(), |p| p.display().to_string()),
                )));
            }
        }
        let mut active = Vec::new();
        for r in rules {
            let settings = config.rules.get(&r.id);
            let severity = match settings.and_then(|s| s.severity) {
                Some(SeverityOverride::Off) => continue,
                Some(SeverityOverride::Warning) => Severity::Warning,
                Some(SeverityOverride::Error) => Severity::Error,
                None => r.severity,
            };
            let ignore = settings.map(|s| s.ignore.clone()).unwrap_or_default();
            active.push(ActiveRule::new(r, severity, &ignore)?);
        }
        let mut syntax = SyntaxSetting::default();
        if let Some(settings) = config.rules.get(SYNTAX_ERROR_RULE) {
            syntax.severity = match settings.severity {
                Some(SeverityOverride::Off) => None,
                Some(SeverityOverride::Error) => Some(Severity::Error),
                Some(SeverityOverride::Warning) | None => Some(Severity::Warning),
            };
            syntax.ignore = globs(&settings.ignore, CONFIG_FILE)?;
        }
        Ok(Self {
            root,
            config,
            rules: active,
            syntax,
            notes,
        })
    }

    /// The files to check. With no `args`, every `.html` and `.ts` file under
    /// the root (respecting `.gitignore`, skipping hidden folders). Each arg
    /// is a file or folder, relative to `cwd`.
    pub fn files(&self, args: &[PathBuf], cwd: &Path) -> Result<Vec<PathBuf>> {
        let mut out = Vec::new();
        if args.is_empty() {
            walk(&self.root, &mut out)?;
        }
        for arg in args {
            let path = cwd.join(arg);
            let path = path
                .canonicalize()
                .map_err(|e| Error::new(format!("{}: {e}", arg.display())))?;
            if !path.starts_with(&self.root) {
                return Err(Error::new(format!(
                    "{} is outside the project ({})",
                    arg.display(),
                    self.root.display()
                )));
            }
            if path.is_dir() {
                walk(&path, &mut out)?;
            } else {
                out.push(path);
            }
        }
        out.sort();
        out.dedup();
        Ok(out)
    }

    /// Path relative to the root, with `/`.
    pub fn rel(&self, path: &Path) -> String {
        let rel = path.strip_prefix(&self.root).unwrap_or(path);
        rel.components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/")
    }

    pub fn check_files(&self, files: &[PathBuf]) -> Result<Outcome> {
        let mut outcome = Outcome::default();
        for path in files {
            let rel = self.rel(path);
            let rules: Vec<&ActiveRule> =
                self.rules.iter().filter(|r| r.applies_to(&rel)).collect();
            outcome.files += 1;
            if rules.is_empty() {
                continue;
            }
            let syntax = self.syntax.for_file(&rel);
            let bytes = std::fs::read(path).map_err(|e| Error::new(format!("{rel}: {e}")))?;
            match String::from_utf8(bytes) {
                Ok(src) => outcome
                    .problems
                    .extend(check_source(&rules, &rel, &src, syntax)),
                // One bad file must not hide the report for the others.
                Err(_) => outcome.problems.extend(syntax.map(|severity| Problem {
                    rule: SYNTAX_ERROR_RULE.into(),
                    severity: severity.as_str(),
                    path: rel.clone(),
                    line: 1,
                    column: 1,
                    end_line: 1,
                    end_column: 1,
                    message: "file is not valid UTF-8; it was not checked".into(),
                })),
            }
        }
        outcome.problems.sort_by(|a, b| {
            (&a.path, a.line, a.column, &a.rule).cmp(&(&b.path, b.line, b.column, &b.rule))
        });
        Ok(outcome)
    }
}

/// Collect checkable files under `dir`. A folder that cannot be read is an
/// error: skipping it would report "No problems" for files never checked.
fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    let walker = ignore::WalkBuilder::new(dir).require_git(false).build();
    for entry in walker {
        let entry = entry.map_err(|e| Error::new(format!("cannot read {}: {e}", dir.display())))?;
        let path = entry.path();
        if entry.file_type().is_some_and(|t| t.is_file())
            && path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| EXTENSIONS.contains(&e))
        {
            out.push(path.to_path_buf());
        }
    }
    Ok(())
}

/// A template, and for an inline template the map back to the `.ts` file.
struct Parsed {
    inline: Option<typescript::InlineTemplate>,
    template: template::Template,
}

impl Parsed {
    /// Source offset of a template offset.
    fn pos(&self, offset: usize) -> usize {
        self.inline
            .as_ref()
            .map_or(offset, |t| t.source_offset(offset))
    }
}

/// Parse a file's templates: the whole file for `.html`, each inline
/// template for `.ts`. With `syntax` set, syntax errors become problems of
/// that severity.
fn templates(
    rel: &str,
    src: &str,
    index: &LineIndex,
    syntax: Option<Severity>,
    problems: &mut Vec<Problem>,
) -> Vec<Parsed> {
    let mut out = Vec::new();
    let mut errors = Vec::new();
    if rel.ends_with(".ts") {
        let found = typescript::inline_templates(src);
        if let Some(err) = found.syntax_error {
            let span = err.span.unwrap_or_default();
            errors.push((
                span.start,
                span.end,
                format!(
                    "TypeScript syntax error; inline templates may be missed: {}",
                    err.message
                ),
            ));
        }
        for tpl in found.templates {
            out.push(Parsed {
                template: template::parse(tpl.text()),
                inline: Some(tpl),
            });
        }
    } else if rel.ends_with(".html") {
        out.push(Parsed {
            inline: None,
            template: template::parse(src),
        });
    }
    for p in &out {
        if let Some(first) = p.template.errors.first() {
            let span = first.span.unwrap_or_default();
            let more = p.template.errors.len() - 1;
            let more = if more > 0 {
                format!(" (+{more} more)")
            } else {
                String::new()
            };
            errors.push((
                p.pos(span.start),
                p.pos(span.end),
                format!("template syntax error: {}{more}", first.message),
            ));
        }
    }
    if let Some(severity) = syntax {
        for (start, end, message) in errors {
            let (line, column) = index.line_col(start);
            let (end_line, end_column) = index.line_col(end);
            problems.push(Problem {
                rule: SYNTAX_ERROR_RULE.into(),
                severity: severity.as_str(),
                path: rel.into(),
                line,
                column,
                end_line,
                end_column,
                message,
            });
        }
    }
    out
}

/// Run `rules` on one file's source. `rel` decides how the file is parsed
/// (`.html`, `.ts`); the rules' `files` and `ignore` globs are not applied
/// here. `syntax` is the severity for syntax errors (`None`: not reported).
pub fn check_source(
    rules: &[&ActiveRule],
    rel: &str,
    src: &str,
    syntax: Option<Severity>,
) -> Vec<Problem> {
    let index = LineIndex::new(src);
    let mut problems = Vec::new();
    let needs_templates = rules.iter().any(|r| {
        r.rule
            .check
            .patterns
            .iter()
            .any(|p| matches!(p, Pattern::TemplateElement(_)))
    });
    if !needs_templates {
        return problems;
    }
    let parsed = templates(rel, src, &index, syntax, &mut problems);
    for r in rules {
        for p in &parsed {
            for el in &p.template.elements {
                let hit = r.rule.check.patterns.iter().find_map(|pat| match pat {
                    Pattern::TemplateElement(sels) => sels.iter().find(|s| s.matches(el)),
                });
                let Some(sel) = hit else { continue };
                let (line, column) = index.line_col(p.pos(el.span.start));
                let (end_line, end_column) = index.line_col(p.pos(el.span.end));
                let message = r
                    .rule
                    .message
                    .clone()
                    .unwrap_or_else(|| format!("`<{}>` matches `{}`", el.name, sel.text));
                problems.push(Problem {
                    rule: r.rule.id.clone(),
                    severity: r.severity.as_str(),
                    path: rel.into(),
                    line,
                    column,
                    end_line,
                    end_column,
                    message,
                });
            }
        }
    }
    problems
}
