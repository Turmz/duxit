//! Checking files: find the project, load config, rules and baseline, parse
//! each file once, run every rule that applies, apply inline exceptions,
//! the baseline and the mode × phase policy.

use crate::baseline::{Baseline, fingerprint};
use crate::builtin::{INVALID_IGNORE_RULE, RULE_ERROR_RULE, SYNTAX_ERROR_RULE};
use crate::checks::{self, Edit, Hit};
use crate::config::{Config, Mode, SeverityOverride};
use crate::index::{self, Index};
use crate::lines::LineIndex;
use crate::pattern::Pattern;
use crate::policy::{Phase, classify};
use crate::rule::{self, Fix, Rule, Severity};
use crate::{CONFIG_FILE, Error, RULES_DIR, Result};
use crate::{builtin, directives};
use duxit_parsers::{PARSER_CRASHED, SyntaxError, scss, template, typescript};
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Extensions duxit checks when it walks a folder.
pub const EXTENSIONS: &[&str] = &[
    "html", "ts", "js", "mjs", "cjs", "jsx", "tsx", "vue", "svelte", "scss", "css",
];

/// A proposed replacement for the enclosing problem's range. Never auto-applied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Suggestion {
    pub original: String,
    pub replacement: String,
}

impl Suggestion {
    pub const LABEL: &'static str = "Review only (not applied)";

    /// Keep each side of the diff on one line, including plugin-provided text.
    pub fn preview(&self) -> [String; 2] {
        let escape = |s: &str| s.chars().flat_map(|c| c.escape_debug()).collect::<String>();
        [
            format!("- {}", escape(&self.original)),
            format!("+ {}", escape(&self.replacement)),
        ]
    }
}

/// One problem in one file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub rule: String,
    /// Effective severity: after mode and baseline (`error` or `warning`).
    pub severity: &'static str,
    /// The problem makes `duxit check` exit 1.
    pub blocking: bool,
    /// The baseline covers it.
    pub baselined: bool,
    /// Path relative to the project root, with `/`.
    pub path: String,
    pub line: usize,
    pub column: usize,
    /// UTF-16 column for editor links. Text and JSON use Unicode scalar columns.
    #[serde(skip)]
    pub editor_column: usize,
    pub end_line: usize,
    pub end_column: usize,
    /// Short "what is wrong".
    pub message: String,
    /// Stable id of the problem's source text, for the baseline.
    pub fingerprint: String,
    /// The rule's severity (after `duxit.json`), before mode and baseline:
    /// in advisory mode `severity` is always `warning`, this is not.
    pub rule_severity: Severity,
    /// A safe fix: the text that replaces the problem's range
    /// (`duxit check --fix` applies it).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<Suggestion>,
    /// Byte range in the file.
    #[serde(skip)]
    pub start: usize,
    #[serde(skip)]
    pub end: usize,
}

impl Problem {
    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error.as_str()
    }

    /// A problem at `start..end` of `src`. `text` is the source text the
    /// fingerprint is built from.
    #[allow(clippy::too_many_arguments)]
    fn new(
        rule: &str,
        severity: Severity,
        rel: &str,
        index: &LineIndex,
        start: usize,
        end: usize,
        message: String,
        text: &str,
    ) -> Self {
        let (line, column) = index.line_col(start);
        let (end_line, end_column) = index.line_col(end);
        Self {
            rule: rule.into(),
            severity: severity.as_str(),
            blocking: false,
            baselined: false,
            path: rel.into(),
            line,
            column,
            editor_column: index.editor_column(line, start),
            end_line,
            end_column,
            message,
            fingerprint: fingerprint(rule, text),
            rule_severity: severity,
            fix: None,
            suggestion: None,
            start,
            end,
        }
    }
}

/// A problem hidden by a `duxit-ignore` comment. Reports list these.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suppressed {
    pub rule: String,
    pub path: String,
    pub line: usize,
    pub column: usize,
    /// UTF-16 column for editor links. Text and JSON use Unicode scalar columns.
    #[serde(skip)]
    pub editor_column: usize,
    pub message: String,
    pub reason: String,
}

/// The problems of one file.
#[derive(Debug, Default)]
pub struct FileResult {
    /// The parser crashed: rules did not see all of the file.
    pub crashed: bool,
    pub problems: Vec<Problem>,
    pub suppressed: Vec<Suppressed>,
}

/// A rule ready to run: globs compiled and settings from `duxit.json` applied.
#[derive(Debug)]
pub struct ActiveRule {
    pub rule: Rule,
    pub severity: Severity,
    /// The rule's options: front-matter defaults, then `duxit.json` values.
    pub options: BTreeMap<String, serde_json::Value>,
    // Each configured option needs at least one match across its globs.
    input_options: Vec<Vec<String>>,
    files: GlobSet,
    ignore: GlobSet,
}

// Only these built-ins interpret options as project-relative input globs.
fn input_keys(pattern: &Pattern) -> &'static [&'static str] {
    match pattern {
        Pattern::Builtin(name) if name == "i18n-id-exists" => &["files"],
        Pattern::Builtin(name) if name == "custom-property-defined" => &["sources", "readers"],
        _ => &[],
    }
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
            options: rule.options.clone(),
            input_options: Vec::new(),
            rule,
            severity,
            files,
            ignore,
        })
    }

    /// Evaluate once per check so a long-lived editor sees newly built inputs.
    pub(crate) fn missing_inputs(&self, index: &Index) -> Vec<rule::Requirement> {
        let mut seen = BTreeSet::new();
        let mut missing = Vec::new();
        // Explicit entries need every glob. An option is a set of alternatives
        // and only becomes a requirement when the entire set matches nothing.
        for entry in &self.rule.requires {
            let files: Vec<_> = entry
                .files
                .iter()
                .filter(|g| {
                    seen.insert(g.as_str()) && index.files(std::slice::from_ref(g)).is_empty()
                })
                .cloned()
                .collect();
            if !files.is_empty() {
                missing.push(rule::Requirement {
                    files,
                    run: entry.run.clone(),
                });
            }
        }
        for patterns in &self.input_options {
            if index.files(patterns).is_empty() {
                let files: Vec<_> = patterns
                    .iter()
                    .filter(|g| seen.insert(g.as_str()))
                    .cloned()
                    .collect();
                if !files.is_empty() {
                    missing.push(rule::Requirement { files, run: None });
                }
            }
        }
        missing
    }

    /// Token files that Duxit could not read. Without them, every token that
    /// they define looks unknown.
    fn crashed_inputs(&self, index: &Index) -> Vec<String> {
        let tokens =
            |p: &Pattern| matches!(p, Pattern::Builtin(n) if n == "custom-property-defined");
        if !self.rule.check.patterns.iter().any(tokens) {
            return Vec::new();
        }
        let globs = ["sources", "readers"].map(|name| checks::strings(&self.options, name));
        let files = index.files(&globs.concat());
        let crashed = files.iter().flat_map(|f| {
            let facts = index.facts(f).unwrap_or_default();
            index.crashed(f, &facts)
        });
        crashed.collect::<BTreeSet<_>>().into_iter().collect()
    }

    /// `files` are the texts to check, which can differ from those on disk.
    fn input_problem(&self, project: &Project, files: &[(PathBuf, Vec<u8>)]) -> Option<Problem> {
        let missing = self.missing_inputs(&project.index);
        let mut crashed = self.crashed_inputs(&project.index);
        crashed.retain(|rel| {
            let given = files.iter().find(|(path, _)| project.rel(path) == *rel);
            given.is_none_or(|(path, bytes)| {
                std::str::from_utf8(bytes).map_or(true, |src| index::facts_of(path, src).crashed)
            })
        });
        if missing.is_empty() && crashed.is_empty() {
            return None;
        }
        let mut message = format!("`{}` did not run:", self.rule.id);
        for entry in missing {
            let verb = if entry.files.len() == 1 { "is" } else { "are" };
            message.push_str(&format!(" {} {verb} missing.", entry.files.join(", ")));
            if let Some(command) = entry.run {
                let command = command.replace(char::is_control, " ");
                message.push_str(&format!(" Run `{command}`, then check again."));
            }
        }
        if !crashed.is_empty() {
            let files = crashed.join(", ");
            message.push_str(&format!(" the parser crashed on {files}. Fix that code."));
        }
        let source = self
            .rule
            .path
            .as_deref()
            .filter(|p| p.parent() == Some(project.root.join(RULES_DIR).as_path()))
            .map_or_else(|| CONFIG_FILE.to_owned(), |p| project.rel(p));
        Some(Problem::new(
            builtin::MISSING_INPUT_RULE,
            self.severity,
            &source,
            &LineIndex::new(""),
            0,
            0,
            message,
            &self.rule.id,
        ))
    }

    pub fn applies_to(&self, rel: &str) -> bool {
        self.files.is_match(rel) && !self.ignore.is_match(rel)
    }
}

pub(crate) fn globs(patterns: &[String], what: &str) -> Result<GlobSet> {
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
    /// Every rule id an inline `duxit-ignore` may name (rules turned off
    /// included).
    pub known: BTreeSet<String>,
    pub baseline: Option<Baseline>,
    /// Non-fatal notes for stderr (unknown rule ids in `duxit.json`, ...).
    pub notes: Vec<String>,
    /// Cross-file facts, cached in `.duxit/cache/`.
    pub index: Index,
    /// `duxit.json` `ignore`: files never checked.
    pub ignore: GlobSet,
}

/// The result of a check run.
#[derive(Debug, Default)]
pub struct Outcome {
    /// Files on which the parser crashed, so their rules saw nothing or less.
    pub crashed: Vec<String>,
    /// Most severe first: blocking, then errors, then warnings; then by
    /// path and position.
    pub problems: Vec<Problem>,
    pub suppressed: Vec<Suppressed>,
    pub files: usize,
    pub mode: Mode,
    pub phase: Option<Phase>,
    /// A hash of each checked file's text, so `apply_fixes` can tell that a
    /// file changed after the check.
    pub hashes: BTreeMap<String, u64>,
    /// Rule, config and agent-hook files this branch changes, for a person
    /// to review. Filled in by the caller (it needs git).
    pub protected_changes: Vec<String>,
}

fn hash(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

impl Outcome {
    /// Files that were not fully read (a syntax error, invalid UTF-8 or nesting
    /// that is too deep): rules may miss problems in them. A baselined
    /// or suppressed error counts too, because the file is still not read.
    pub fn not_fully_checked(&self) -> usize {
        let found = self.problems.iter().map(|p| (&p.rule, &p.path));
        let suppressed = self.suppressed.iter().map(|s| (&s.rule, &s.path));
        found
            .chain(suppressed)
            .filter(|(rule, _)| *rule == SYNTAX_ERROR_RULE)
            .map(|(_, path)| path)
            .collect::<BTreeSet<_>>()
            .len()
    }

    pub fn errors(&self) -> usize {
        self.problems.iter().filter(|p| p.is_error()).count()
    }

    pub fn warnings(&self) -> usize {
        self.problems.len() - self.errors()
    }

    pub fn blocking(&self) -> usize {
        self.problems.iter().filter(|p| p.blocking).count()
    }

    pub fn baselined(&self) -> usize {
        self.problems.iter().filter(|p| p.baselined).count()
    }
}

/// The nearest folder at or above `start` that has a `duxit.json`.
pub fn find_root(start: &Path) -> Result<PathBuf> {
    let start =
        dunce::canonicalize(start).map_err(|e| Error::new(format!("{}: {e}", start.display())))?;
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
    /// is an error. The baseline is loaded separately ([`Self::load_baseline`]),
    /// so `duxit baseline` can rebuild a broken one.
    pub fn load(root: &Path) -> Result<Self> {
        let config = Config::load(&root.join(CONFIG_FILE))?;
        let mut rules = crate::plugins::load(root, &config.plugins)?;
        for (_, r) in rule::load_dir(&root.join(RULES_DIR))? {
            rules.push(r?);
        }
        Self::new(root.to_path_buf(), config, rules)
    }

    /// Read policy and cross-file facts from the same commit. External plugins
    /// and ignored generated inputs can come from the working tree.
    pub fn load_snapshot(root: &Path, tree: Box<dyn crate::index::Snapshot>) -> Result<Self> {
        let read = |path: &Path| {
            String::from_utf8(tree.read(path)?)
                .map_err(|e| Error::new(format!("{}: {e}", path.display())))
        };
        let config = Config::parse(&read(&root.join(CONFIG_FILE))?, CONFIG_FILE)?;
        let mut rules = crate::plugins::load(root, &config.plugins)?;
        let dir = root.join(RULES_DIR);
        for path in tree
            .paths()
            .iter()
            .filter(|p| p.parent() == Some(&dir) && p.extension().is_some_and(|ext| ext == "md"))
        {
            let mut rule = Rule::parse(&read(path)?, &path.display().to_string())?;
            rule.path = Some(path.clone());
            rules.push(rule);
        }
        let path = root.join(crate::baseline::BASELINE_FILE);
        let baseline = if tree.paths().contains(&path) {
            Some(Baseline::parse(&read(&path)?)?)
        } else {
            None
        };
        let index = Index::from_snapshot(root, &config.scss.load_paths, tree);
        let mut project = Self::with_index(root.to_path_buf(), config, rules, index)?;
        project.baseline = baseline;
        Ok(project)
    }

    /// Load `.duxit/baseline.json`, if the project has one.
    pub fn load_baseline(&mut self) -> Result<()> {
        self.baseline = Baseline::load(&self.root)?;
        Ok(())
    }

    pub fn new(root: PathBuf, config: Config, rules: Vec<Rule>) -> Result<Self> {
        let index = Index::new(&root, &config.scss.load_paths);
        Self::with_index(root, config, rules, index)
    }

    fn with_index(root: PathBuf, config: Config, rules: Vec<Rule>, index: Index) -> Result<Self> {
        let mut notes = Vec::new();
        for (id, settings) in &config.rules {
            if id != SYNTAX_ERROR_RULE && !rules.iter().any(|r| &r.id == id) {
                // A built-in rule that is not loaded is off, as asked.
                let off = settings.severity == Some(SeverityOverride::Off);
                if off && crate::plugins::of(id).is_some() {
                    continue;
                }
                notes.push(format!(
                    "{CONFIG_FILE}: rule `{id}` is not loaded; its settings are ignored{}",
                    crate::plugins::hint(id)
                ));
            }
        }
        let mut seen = BTreeMap::new();
        for r in &rules {
            if builtin::get(&r.id).is_some() {
                return Err(Error::new(format!(
                    "rule id `{}` is reserved for a built-in rule ({})",
                    r.id,
                    r.path
                        .as_ref()
                        .map_or("?".into(), |p| p.display().to_string()),
                )));
            }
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

        let mut known: BTreeSet<String> = rules.iter().map(|r| r.id.clone()).collect();
        known.insert(SYNTAX_ERROR_RULE.into());
        let mut active = Vec::new();
        for r in rules {
            let settings = config.rules.get(&r.id);
            // Checked before a disabled rule is skipped, so a typo does not
            // wait until the rule is turned back on.
            let options = match settings {
                Some(s) => merged_options(&r, &s.options)?,
                None => r.options.clone(),
            };
            if r.check
                .patterns
                .iter()
                .any(|p| matches!(p,Pattern::Builtin(name) if name=="test-file-exists"))
            {
                checks::validate_test_pattern(&options, &r.id)?;
            }
            let severity = match settings.and_then(|s| s.severity) {
                Some(SeverityOverride::Off) => continue,
                Some(SeverityOverride::Warning) => Severity::Warning,
                Some(SeverityOverride::Error) => Severity::Error,
                None => r.severity,
            };
            let ignore = settings.map(|s| s.ignore.clone()).unwrap_or_default();
            let mut input_options = Vec::new();
            // Glob options (`files` of i18n-id-exists, `sources` of
            // custom-property-defined): a typo must fail, not match nothing.
            for &key in r.check.patterns.iter().flat_map(input_keys) {
                if let Some(list) = options.get(key).and_then(|v| v.as_array()) {
                    let list: Vec<String> = list
                        .iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect();
                    globs(&list, &format!("rule `{}` option `{key}`", r.id))?;
                    // A path that finds nothing (a typo, an unbuilt `dist`) would make
                    // the rule pass or fail on everything. A built-in default, like
                    // `**/*.xlf` in a project without translations, stays optional.
                    let built_in = r
                        .path
                        .as_ref()
                        .is_some_and(|p| crate::plugins::NAMES.iter().any(|n| p.starts_with(n)));
                    let set_here =
                        !built_in || settings.is_some_and(|s| s.options.contains_key(key));
                    // Readers are optional consumers, never prerequisites.
                    if key != "readers" && set_here && !list.is_empty() {
                        input_options.push(list);
                    }
                }
            }
            let mut a = ActiveRule::new(r, severity, &ignore)?;
            a.options = options;
            a.input_options = input_options;
            active.push(a);
        }
        let mut syntax = SyntaxSetting::default();
        if let Some(settings) = config.rules.get(SYNTAX_ERROR_RULE) {
            if let Some(key) = settings.options.keys().next() {
                return Err(Error::new(format!(
                    "{CONFIG_FILE}: rules.{SYNTAX_ERROR_RULE}: unknown option `{key}` (it has none)"
                )));
            }
            syntax.severity = match settings.severity {
                Some(SeverityOverride::Off) => None,
                Some(SeverityOverride::Error) => Some(Severity::Error),
                Some(SeverityOverride::Warning) | None => Some(Severity::Warning),
            };
            syntax.ignore = globs(&settings.ignore, CONFIG_FILE)?;
        }
        Ok(Self {
            index,
            ignore: globs(&config.ignore, CONFIG_FILE)?,
            root,
            config,
            rules: active,
            syntax,
            known,
            baseline: None,
            notes,
        })
    }

    /// The files to check. With no `args`, every checkable file under the
    /// root (respecting `.gitignore`, skipping hidden folders, minified files
    /// and, by default, node_modules). Each arg is a
    /// file or folder, relative to `cwd`. Files matching `duxit.json`
    /// `ignore` are left out.
    pub fn files(&self, args: &[PathBuf], cwd: &Path) -> Result<Vec<PathBuf>> {
        let mut out = Vec::new();
        if args.is_empty() {
            walk(&self.root, &mut out, self.config.include_node_modules)?;
        }
        for arg in args {
            let path = cwd.join(arg);
            let path = dunce::canonicalize(&path)
                .map_err(|e| Error::new(format!("{}: {e}", arg.display())))?;
            if !path.starts_with(&self.root) {
                return Err(Error::new(format!(
                    "{} is outside the project ({})",
                    arg.display(),
                    self.root.display()
                )));
            }
            if path.is_dir() {
                walk(&path, &mut out, self.config.include_node_modules)?;
            } else {
                out.push(path);
            }
        }
        out.retain(|p| !self.ignore.is_match(self.rel(p)));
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

    /// Check `files`. With a `phase`, apply the baseline and the mode ×
    /// phase policy; without one (`duxit baseline`), keep rule severities
    /// and nothing blocks.
    pub fn check_files(&self, files: &[PathBuf], phase: Option<Phase>) -> Result<Outcome> {
        let mut contents = Vec::with_capacity(files.len());
        for path in files {
            let bytes =
                std::fs::read(path).map_err(|e| Error::new(format!("{}: {e}", self.rel(path))))?;
            contents.push((path.clone(), bytes));
        }
        self.check_contents(&contents, phase)
    }

    /// Like `check_files`, with each file's bytes given: for example the
    /// committed version, for a push. Cross-file facts come from this project’s index.
    pub fn check_contents(
        &self,
        files: &[(PathBuf, Vec<u8>)],
        phase: Option<Phase>,
    ) -> Result<Outcome> {
        let mut outcome = Outcome {
            mode: self.config.mode,
            phase,
            ..Outcome::default()
        };
        self.index.refresh_inputs();
        let mut available = vec![None; self.rules.len()];
        for (path, bytes) in files {
            let rel = self.rel(path);
            let mut rules = Vec::new();
            let mut applicable = false;
            for (rule, ready) in self.rules.iter().zip(&mut available) {
                if !rule.applies_to(&rel) {
                    continue;
                }
                applicable = true;
                if *ready.get_or_insert_with(|| {
                    if let Some(problem) = rule.input_problem(self, files) {
                        outcome.problems.push(problem);
                        return false;
                    }
                    true
                }) {
                    rules.push(rule);
                }
            }
            outcome.files += 1;
            // Read even with no rule to run: `duxit-ignore` comments are
            // validated in every checked file.
            let syntax = if !applicable {
                None
            } else {
                self.syntax.for_file(&rel)
            };
            match String::from_utf8(bytes.clone()) {
                Ok(src) => {
                    outcome.hashes.insert(rel.clone(), hash(&src));
                    let r = check_source(&rules, &self.known, &self.index, &rel, &src, syntax);
                    outcome.problems.extend(r.problems);
                    outcome.suppressed.extend(r.suppressed);
                    if r.crashed {
                        outcome.crashed.push(rel);
                    }
                }
                // One bad file must not hide the report for the others.
                Err(_) => {
                    if let Some(severity) = syntax {
                        let message = "file is not valid UTF-8; it was not checked".to_string();
                        let index = LineIndex::new("");
                        outcome.problems.push(Problem::new(
                            SYNTAX_ERROR_RULE,
                            severity,
                            &rel,
                            &index,
                            0,
                            0,
                            message.clone(),
                            &message,
                        ));
                    }
                }
            }
        }
        if let Some(phase) = phase {
            if let Some(b) = &self.baseline {
                // Match in source order, so the first identical problems
                // are the baselined ones.
                outcome
                    .problems
                    .sort_by(|a, b| position(a).cmp(&position(b)));
                b.apply(&mut outcome.problems);
            }
            for p in &mut outcome.problems {
                let (severity, blocking) =
                    classify(self.config.mode, phase, p.rule_severity, p.baselined);
                p.severity = severity.as_str();
                p.blocking = blocking;
            }
        }
        outcome.problems.sort_by(|a, b| {
            (!a.blocking, !a.is_error(), position(a)).cmp(&(
                !b.blocking,
                !b.is_error(),
                position(b),
            ))
        });
        outcome
            .suppressed
            .sort_by(|a, b| (&a.path, a.line, a.column).cmp(&(&b.path, b.line, b.column)));
        self.index.check_reads()?;
        self.index.save();
        Ok(outcome)
    }

    /// Apply the safe fixes of `outcome` to the files. Fixes that overlap
    /// an earlier one in the same file are skipped, and so is a file that
    /// changed after the check (its offsets are stale). Returns the number
    /// of fixes applied, of files changed, and the files skipped.
    pub fn apply_fixes(&self, outcome: &Outcome) -> Result<(usize, usize, Vec<String>)> {
        let mut by_file: BTreeMap<&str, Vec<&Problem>> = BTreeMap::new();
        for p in outcome.problems.iter().filter(|p| p.fix.is_some()) {
            by_file.entry(&p.path).or_default().push(p);
        }
        let (mut fixes, mut files, mut stale) = (0, 0, Vec::new());
        for (rel, mut problems) in by_file {
            let path = self.root.join(rel);
            let mut src =
                std::fs::read_to_string(&path).map_err(|e| Error::new(format!("{rel}: {e}")))?;
            if outcome.hashes.get(rel) != Some(&hash(&src)) {
                stale.push(rel.to_string());
                continue;
            }
            problems.sort_by_key(|p| std::cmp::Reverse((p.start, p.end)));
            let mut limit = usize::MAX;
            let mut applied = 0;
            for p in problems {
                let fits = p.end <= limit
                    && p.end <= src.len()
                    && src.is_char_boundary(p.start)
                    && src.is_char_boundary(p.end);
                if !fits {
                    continue;
                }
                src.replace_range(p.start..p.end, p.fix.as_deref().unwrap_or_default());
                limit = p.start;
                applied += 1;
            }
            if applied > 0 {
                std::fs::write(&path, src).map_err(|e| Error::new(format!("{rel}: {e}")))?;
                fixes += applied;
                files += 1;
            }
        }
        Ok((fixes, files, stale))
    }
}

fn position(p: &Problem) -> (&str, usize, usize, &str) {
    (&p.path, p.line, p.column, &p.rule)
}

/// A rule's options with `duxit.json` values applied. Each must be declared
/// in the rule's front matter `options`, with a value of the same JSON type
/// as its default.
fn merged_options(
    rule: &Rule,
    given: &BTreeMap<String, serde_json::Value>,
) -> Result<BTreeMap<String, serde_json::Value>> {
    let mut options = rule.options.clone();
    // Also accept the grouped options syntax for Unslop, keeping the normal
    // flattened Duxit form for compatibility with the rest of the rules.
    let unslop = rule
        .path
        .as_ref()
        .is_some_and(|p| p.starts_with("@duxit/unslop"));
    if unslop && let Some(group) = given.get("options") {
        let group = group
            .as_object()
            .ok_or_else(|| Error::new(format!("rules.{}.options must be an object", rule.id)))?;
        let mut flat = given.clone();
        flat.remove("options");
        for (key, value) in group {
            if key == "options" || flat.insert(key.clone(), value.clone()).is_some() {
                return Err(Error::new(format!(
                    "rules.{}: invalid or duplicate option {key}",
                    rule.id
                )));
            }
        }
        return merged_options(rule, &flat);
    }
    for (key, value) in given {
        let Some(default) = rule.options.get(key) else {
            let known: Vec<&str> = rule.options.keys().map(String::as_str).collect();
            let known = if known.is_empty() {
                "it has none".to_string()
            } else {
                format!("options: {}", known.join(", "))
            };
            return Err(Error::new(format!(
                "{CONFIG_FILE}: rules.{}: unknown option `{key}` ({known})",
                rule.id
            )));
        };
        if !default.is_null() && json_type(default) != json_type(value) {
            return Err(Error::new(format!(
                "{CONFIG_FILE}: rules.{}.{key}: expected {}, found {}",
                rule.id,
                json_type(default),
                json_type(value)
            )));
        }
        if unslop {
            let valid = match key.as_str() {
                "scale" => value.as_array().is_some_and(|a| {
                    !a.is_empty() && a.iter().all(|n| n.as_f64().is_some_and(|n| n >= 0.))
                }),
                "phrases" => value.as_array().is_some_and(|a| {
                    a.iter()
                        .all(|v| v.as_str().is_some_and(|s| !s.trim().is_empty()))
                }),
                "maxWeight" => value.as_f64().is_some_and(|n| (1.0..=1000.0).contains(&n)),
                "maxMs" | "maxSize" => value.as_f64().is_some_and(|n| n >= 0.),
                _ => value.as_u64().is_some(),
            };
            if !valid {
                return Err(Error::new(format!(
                    "{CONFIG_FILE}: rules.{}.{key}: invalid value {value}",
                    rule.id
                )));
            }
        }
        options.insert(key.clone(), value.clone());
    }
    Ok(options)
}

fn json_type(v: &serde_json::Value) -> &'static str {
    match v {
        serde_json::Value::Null => "null",
        serde_json::Value::Bool(_) => "a boolean",
        serde_json::Value::Number(_) => "a number",
        serde_json::Value::String(_) => "a string",
        serde_json::Value::Array(_) => "an array",
        serde_json::Value::Object(_) => "an object",
    }
}

/// `app.min.js`, `site.min.css`: a tool made it, so nobody fixes it by hand.
pub fn minified(path: &Path) -> bool {
    path.file_stem()
        .and_then(|s| Path::new(s).extension())
        .is_some_and(|e| e == "min")
}

/// Collect checkable files under `dir`. A folder that cannot be read is an
/// error: skipping it would report "No problems" for files never checked.
pub(crate) fn walk(dir: &Path, out: &mut Vec<PathBuf>, include_node_modules: bool) -> Result<()> {
    // A fresh npm project need not have a .gitignore. Skip dependencies
    // during discovery but allow an explicitly requested directory.
    let walker = ignore::WalkBuilder::new(dir)
        .require_git(false)
        .filter_entry(move |entry| {
            include_node_modules || entry.depth() == 0 || entry.file_name() != "node_modules"
        })
        .build();
    for entry in walker {
        let entry = entry.map_err(|e| Error::new(format!("cannot read {}: {e}", dir.display())))?;
        let path = entry.path();
        if entry.file_type().is_some_and(|t| t.is_file())
            && path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| EXTENSIONS.contains(&e))
            && !minified(path)
        {
            out.push(path.to_path_buf());
        }
    }
    Ok(())
}

/// A template, and for an inline template the map back to the `.ts` file.
pub struct Parsed {
    pub inline: Option<typescript::InlineTemplate>,
    pub template: template::Template,
}

impl Parsed {
    /// Source offset of a template offset.
    pub fn pos(&self, offset: usize) -> usize {
        self.inline
            .as_ref()
            .map_or(offset, |t| t.source_offset(offset))
    }
}

/// One file, parsed once for every rule.
pub struct FileCtx<'a> {
    pub rel: &'a str,
    /// The absolute path (it may not exist, for a rule fixture).
    pub path: PathBuf,
    pub src: &'a str,
    /// The whole file for `.html`; the inline templates for `.ts`.
    pub templates: &'a [Parsed],
    /// TypeScript and JavaScript files.
    pub module: Option<&'a typescript::Module>,
    /// `.scss` and `.css` files.
    pub sheet: Option<&'a scss::Stylesheet>,
    pub(crate) design: std::cell::OnceCell<Vec<checks::unslop::Scope>>,
    /// The JS rules' `file` object, built on first use.
    pub js: std::cell::OnceCell<(String, Utf16)>,
    /// Files that a check needs and that crashed the parser: it did not run.
    pub unread: std::cell::RefCell<Vec<String>>,
}

fn extension(rel: &str) -> &str {
    rel.rsplit_once('.').map_or("", |(_, e)| e)
}

/// Parse a file by its extension: `.ts` (with its inline templates),
/// `.html`, `.scss`/`.css`. Syntax errors are collected as
/// `(start, end, message)`.
pub(crate) fn parse_file(
    rel: &str,
    src: &str,
    errors: &mut Vec<(usize, usize, String)>,
) -> (
    Vec<Parsed>,
    Option<typescript::Module>,
    Option<scss::Stylesheet>,
) {
    let mut templates = Vec::new();
    let mut module = None;
    let mut sheet = None;
    match extension(rel) {
        ext @ ("ts" | "js" | "mjs" | "cjs" | "jsx" | "tsx") => {
            let kind = if rel.ends_with(".d.ts") { "d.ts" } else { ext };
            let mut m = typescript::module_for_extension(src, kind);
            let language = if matches!(ext, "ts" | "tsx") {
                "TypeScript"
            } else {
                "JavaScript"
            };
            if let Some(err) = &m.syntax_error {
                let span = err.span.unwrap_or_default();
                errors.push((
                    span.start,
                    span.end,
                    format!(
                        "{language} syntax error; some problems may be missed: {}",
                        err.message
                    ),
                ));
            }
            for tpl in std::mem::take(&mut m.templates) {
                templates.push(Parsed {
                    template: template::parse_component(tpl.text()),
                    inline: Some(tpl),
                });
            }
            if !m.jsx_elements.is_empty() {
                templates.push(Parsed {
                    inline: None,
                    template: template::Template {
                        elements: std::mem::take(&mut m.jsx_elements),
                        ..Default::default()
                    },
                });
            }
            module = Some(m);
        }
        ext @ ("vue" | "svelte") => {
            let (language, component) = if ext == "svelte" {
                ("Svelte", duxit_parsers::svelte::parse(src))
            } else {
                ("Vue", duxit_parsers::vue::parse(src))
            };
            if let Some(error) = reported(&component.errors) {
                let span = error.span.unwrap_or_default();
                errors.push((
                    span.start,
                    span.end,
                    describe(language, &error.message, component.errors.len()),
                ));
            }
            templates.push(Parsed {
                inline: None,
                template: component.template,
            });
            module = Some(component.script);
            sheet = component.styles;
        }
        "html" => templates.push(Parsed {
            inline: None,
            template: if rel.ends_with(".component.html") {
                template::parse_component(src)
            } else {
                template::parse(src)
            },
        }),
        "scss" | "css" => {
            let s = scss::stylesheet_as(src, extension(rel) == "scss");
            if let Some(first) = reported(&s.errors) {
                let span = first.span.unwrap_or_default();
                errors.push((
                    span.start,
                    span.end,
                    describe("SCSS", &first.message, s.errors.len()),
                ));
            }
            sheet = Some(s);
        }
        _ => {}
    }
    for p in &templates {
        if let Some(first) = reported(&p.template.errors) {
            let span = first.span.unwrap_or_default();
            errors.push((
                p.pos(span.start),
                p.pos(span.end),
                describe("template", &first.message, p.template.errors.len()),
            ));
        }
    }
    (templates, module, sheet)
}

/// The error to report for a file: a crash if there is one, else the first.
fn reported(errors: &[SyntaxError]) -> Option<&SyntaxError> {
    let crash = errors.iter().find(|e| e.message == PARSER_CRASHED);
    crash.or_else(|| errors.first())
}

/// The message for the reported one of `count` errors. Biome reports its depth limit
/// as a syntax error, but such a file can be valid.
fn describe(language: &str, message: &str, count: usize) -> String {
    let more = more(count);
    if message == PARSER_CRASHED {
        return format!("the {language} {PARSER_CRASHED}{more}");
    }
    if message.starts_with("Syntax nesting exceeds maximum depth") {
        return format!("{language} is nested too deeply; the deepest code was not checked{more}");
    }
    format!("{language} syntax error: {message}{more}")
}

/// ` (+N more)` for `count` errors, of which one is shown.
fn more(count: usize) -> String {
    if count > 1 {
        format!(" (+{} more)", count - 1)
    } else {
        String::new()
    }
}

/// Every hit of one pattern in a file.
fn pattern_hits(pattern: &Pattern, rule: &ActiveRule, file: &FileCtx, index: &Index) -> Vec<Hit> {
    let hit = |start, end, message: String| Hit {
        start,
        end,
        message: rule.rule.message.clone().unwrap_or(message),
        edit: None,
    };
    let mut out = Vec::new();
    match pattern {
        Pattern::TemplateElement(sels) => {
            for p in file.templates {
                let tree = crate::pattern::Tree::new(&p.template.elements);
                let mut matches = vec![None; p.template.elements.len()];
                for sel in sels {
                    for (slot, hit) in matches.iter_mut().zip(tree.select(sel, false)) {
                        if hit && slot.is_none() {
                            *slot = Some(sel);
                        }
                    }
                }
                for (el, matched) in p.template.elements.iter().zip(matches) {
                    if let Some(sel) = matched {
                        out.push(hit(
                            p.pos(el.span.start),
                            p.pos(el.span.end),
                            format!("`<{}>` matches `{}`", el.name, sel.text),
                        ));
                    }
                }
            }
        }
        Pattern::Import(specs) => {
            for i in file
                .module
                .map(|m| m.imports.as_slice())
                .unwrap_or_default()
            {
                if let Some(spec) = specs.iter().find(|s| s.matches(i)) {
                    out.push(hit(
                        i.span.start,
                        i.span.end,
                        format!("import of `{}` matches `{}`", i.source, spec.source),
                    ));
                }
            }
        }
        Pattern::Template(pattern) => {
            if let Some(module) = file.module {
                for span in &module.literals {
                    let text = &file.src[span.start..span.end];
                    if let Some(body) = text.strip_prefix('`').and_then(|v| v.strip_suffix('`'))
                        && (if pattern.contains('*') {
                            crate::pattern::wildcard(pattern, body)
                        } else {
                            body.contains(pattern)
                        })
                    {
                        out.push(hit(
                            span.start,
                            span.end,
                            format!("template literal matches `{pattern}`"),
                        ));
                    }
                }
            }
        }
        Pattern::Member(name) => {
            if let Some(module) = file.module {
                for span in module.matching_members(name) {
                    out.push(hit(span.start, span.end, format!("reference to `{name}`")));
                }
            }
        }
        Pattern::AtRule(want) | Pattern::Declaration(want) => {
            if let Some(sheet) = file.sheet {
                let spans = if matches!(pattern, Pattern::AtRule(_)) {
                    &sheet.at_rules
                } else {
                    &sheet.declaration_spans
                };
                for span in spans {
                    let got = &file.src[span.start..span.end];
                    if crate::pattern::css_matches(want, got) {
                        out.push(hit(span.start, span.end, format!("style matches `{want}`")));
                    }
                }
            }
        }
        Pattern::Call(call) => {
            let message =
                |c: &typescript::Call| format!("`{}` call matches `{}`", c.name, call.text);
            for c in file.module.map(|m| m.calls.as_slice()).unwrap_or_default() {
                if call.matches(c) {
                    out.push(hit(c.span.start, c.span.end, message(c)));
                }
            }
            // Template expressions: parse each as TypeScript.
            for p in file.templates {
                for e in &p.template.expressions {
                    let text = match p.inline.as_ref() {
                        Some(t) => &t.text()[e.start..e.end],
                        None => &file.src[e.start..e.end],
                    };
                    let calls = if extension(file.rel) == "vue" {
                        duxit_parsers::vue::expression_calls(text)
                    } else {
                        typescript::expression_calls(text)
                    };
                    for c in calls {
                        if call.matches(&c) {
                            let (s, t) = (e.start + c.span.start, e.start + c.span.end);
                            out.push(hit(p.pos(s), p.pos(t), message(&c)));
                        }
                    }
                }
            }
        }
        Pattern::Builtin(name) if let Some(id) = name.strip_prefix("unslop/") => {
            out = checks::unslop::run(
                id,
                file,
                &rule.options,
                rule.rule.message.as_deref().unwrap_or(name),
            );
        }
        Pattern::Builtin(name) => {
            let inputs = rule
                .rule
                .requires
                .iter()
                .map(|entry| entry.files.as_slice());
            out = index.with_inputs(inputs, || checks::run(name, file, &rule.options, index));
        }
        // Run by `run_rules`, which reports a failing rule apart.
        Pattern::Js(_) => {}
    }
    out
}

/// Byte offsets (Rust) to and from UTF-16 offsets (what JS string
/// indexes count). `None` for ASCII files, where both are the same; the
/// length bounds them.
pub struct Utf16(usize, Option<(Vec<usize>, Vec<Option<usize>>)>);

impl Utf16 {
    fn new(src: &str) -> Self {
        if src.is_ascii() {
            return Self(src.len(), None);
        }
        let mut to_u = vec![0; src.len() + 1];
        let mut to_b = Vec::with_capacity(src.len() + 1);
        for (b, c) in src.char_indices() {
            to_u[b] = to_b.len();
            to_b.push(Some(b));
            // The second unit of a surrogate pair is not a char boundary.
            if c.len_utf16() == 2 {
                to_b.push(None);
            }
            for i in 1..c.len_utf8() {
                to_u[b + i] = to_b.len();
            }
        }
        to_u[src.len()] = to_b.len();
        to_b.push(Some(src.len()));
        Self(src.len(), Some((to_u, to_b)))
    }

    fn unit(&self, byte: usize) -> usize {
        self.1.as_ref().map_or(byte, |(u, _)| u[byte])
    }

    fn byte(&self, unit: usize) -> Option<usize> {
        match &self.1 {
            None => (unit <= self.0).then_some(unit),
            Some((_, b)) => b.get(unit).copied().flatten(),
        }
    }
}

/// The `file` object a JS rule gets, without `options` (they differ per
/// rule), as JSON. Positions are UTF-16 offsets in `file.source`, also
/// for inline templates. Built once per file.
fn js_input(file: &FileCtx) -> (String, Utf16) {
    let u = Utf16::new(file.src);
    let span = |p: &Parsed, s: duxit_parsers::Span| (u.unit(p.pos(s.start)), u.unit(p.pos(s.end)));
    let mut elements = Vec::new();
    for p in file.templates {
        let base = elements.len();
        let tree = crate::pattern::Tree::new(&p.template.elements);
        for (el, parent) in p.template.elements.iter().zip(tree.parents) {
            let parent = parent.map(|i| base + i);
            let (start, end) = span(p, el.span);
            let attrs: Vec<_> = el
                .attrs
                .iter()
                .map(|a| {
                    let (start, end) = span(p, a.span);
                    serde_json::json!({"name": a.name, "value": a.value, "start": start, "end": end})
                })
                .collect();
            elements.push(
                serde_json::json!({"name": el.name, "parent": parent, "start": start, "end": end, "attrs": attrs}),
            );
        }
    }
    let module = file.module;
    let imports: Vec<_> = module
        .map(|m| m.imports.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|i| {
            serde_json::json!({"source": i.source, "start": u.unit(i.span.start), "end": u.unit(i.span.end)})
        })
        .collect();
    let calls: Vec<_> = module
        .map(|m| m.calls.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|c| {
            serde_json::json!({"name": c.name, "member": c.member, "constructor": c.constructor, "args": c.args,
                               "start": u.unit(c.span.start), "end": u.unit(c.span.end)})
        })
        .collect();
    let lang = Path::new(file.rel)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    let input = serde_json::json!({
        "path": file.rel,
        "lang": lang,
        "source": file.src,
        "elements": elements,
        "imports": imports,
        "calls": calls,
    });
    (input.to_string(), u)
}

/// Run a JS rule. `Err` when the rule itself fails: it throws, runs too
/// long or reports a range outside the file.
fn js_hits(name: &str, rule: &ActiveRule, file: &FileCtx) -> std::result::Result<Vec<Hit>, String> {
    let (input, u) = file.js.get_or_init(|| js_input(file));
    let options = serde_json::to_string(&rule.options).expect("options serialize");
    let code = rule.rule.js.as_deref().unwrap_or_default();
    let mut hits = Vec::new();
    for r in crate::js::run(code, name, input, &options)? {
        let (Some(start), Some(end)) = (u.byte(r.start), u.byte(r.end)) else {
            return Err(format!(
                "report at {}..{} is outside the file",
                r.start, r.end
            ));
        };
        if start > end {
            return Err(format!(
                "report at {}..{} ends before it starts",
                r.start, r.end
            ));
        }
        // The report's own text wins; the rule's `message:` fills in when
        // `report` got none.
        let message = match (r.message.is_empty(), &rule.rule.message) {
            (false, _) => r.message,
            (true, Some(m)) => m.clone(),
            (true, None) => format!("`{}`", rule.rule.id),
        };
        hits.push(Hit {
            start,
            end,
            message,
            edit: r.fix.map(Edit::Safe),
        });
    }
    Ok(hits)
}

fn run_rules(
    rules: &[&ActiveRule],
    index: &Index,
    rel: &str,
    src: &str,
    lines: &LineIndex,
    syntax: Option<Severity>,
) -> (Vec<Problem>, bool) {
    let mut problems = Vec::new();
    if rules.is_empty() && syntax.is_none() {
        return (problems, false);
    }
    let mut errors = Vec::new();
    let (templates, module, sheet) = parse_file(rel, src, &mut errors);
    let crashed = errors.iter().any(|e| e.2.contains(PARSER_CRASHED));
    if let Some(severity) = syntax {
        for (start, end, message) in errors {
            // Biome can point inside a character.
            let start = src.floor_char_boundary(start);
            let end = src.floor_char_boundary(end).max(start);
            // Not the message: its wording can change with a parser update.
            let text = context(src, start, end);
            problems.push(Problem::new(
                SYNTAX_ERROR_RULE,
                severity,
                rel,
                lines,
                start,
                end,
                message,
                text,
            ));
        }
    }
    // What is left of the file would give false problems.
    if crashed {
        return (problems, true);
    }
    let file = FileCtx {
        rel,
        path: index.root().join(rel),
        src,
        templates: &templates,
        module: module.as_ref(),
        sheet: sheet.as_ref(),
        design: std::cell::OnceCell::new(),
        js: std::cell::OnceCell::new(),
        unread: Default::default(),
    };
    for r in rules {
        // One problem per rule and range, even if several patterns match.
        let mut seen = BTreeSet::new();
        for pattern in &r.rule.check.patterns {
            let hits = match pattern {
                Pattern::Js(name) => match js_hits(name, r, &file) {
                    Ok(hits) => hits,
                    // A broken rule is duxit's own problem, under its own id:
                    // never a "flag" of the rule, and never baselined.
                    Err(e) => {
                        let message = format!("rule `{}` failed: {e}", r.rule.id);
                        problems.push(Problem::new(
                            RULE_ERROR_RULE,
                            Severity::Error,
                            rel,
                            lines,
                            0,
                            0,
                            message.clone(),
                            &message,
                        ));
                        continue;
                    }
                },
                _ => pattern_hits(pattern, r, &file, index),
            };
            let unread = file.unread.take();
            if !unread.is_empty() {
                let message = format!(
                    "`{}` did not run on this file: the parser crashed on {}. Fix that code.",
                    r.rule.id,
                    unread.join(", ")
                );
                problems.push(Problem::new(
                    builtin::MISSING_INPUT_RULE,
                    r.severity,
                    rel,
                    lines,
                    0,
                    0,
                    message,
                    &r.rule.id,
                ));
            }
            for h in hits {
                if !seen.insert((h.start, h.end)) {
                    continue;
                }
                let mut p = Problem::new(
                    &r.rule.id,
                    r.severity,
                    rel,
                    lines,
                    h.start,
                    h.end,
                    h.message,
                    &src[h.start..h.end],
                );
                match (r.rule.fix, h.edit) {
                    (Fix::Safe, Some(Edit::Safe(text))) => p.fix = Some(text),
                    (Fix::Patch, Some(Edit::Safe(replacement) | Edit::Review(replacement))) => {
                        p.suggestion = Some(Suggestion {
                            original: src[h.start..h.end].into(),
                            replacement,
                        });
                    }
                    _ => {}
                }
                problems.push(p);
            }
        }
    }
    (problems, false)
}

/// The source a syntax error points at, for its fingerprint: the whole
/// lines `start..end` touch, so a zero-width span still has text and the
/// same diagnostic on another line gets another fingerprint.
fn context(src: &str, start: usize, end: usize) -> &str {
    let start = start.min(src.len());
    let end = end.clamp(start, src.len());
    let from = src[..start].rfind('\n').map_or(0, |p| p + 1);
    let to = src[end..].find('\n').map_or(src.len(), |p| end + p);
    &src[from..to]
}

/// Run `rules` on one file's source and apply its `duxit-ignore` comments.
/// `rel` decides how the file is parsed (`.html`, `.ts`); the rules' `files`
/// and `ignore` globs are not applied here. `syntax` is the severity for
/// syntax errors (`None`: not reported). `known` lists the rule ids a
/// `duxit-ignore` may name.
pub fn check_source(
    rules: &[&ActiveRule],
    known: &BTreeSet<String>,
    index: &Index,
    rel: &str,
    src: &str,
    syntax: Option<Severity>,
) -> FileResult {
    let lines = LineIndex::new(src);
    let (problems, crashed) = run_rules(rules, index, rel, src, &lines, syntax);
    FileResult {
        crashed,
        ..apply_directives(problems, known, rel, src, &lines)
    }
}

/// Hide problems named by a valid `duxit-ignore` on their line. A directive
/// with no reason, no rule id or an unknown rule id is itself a problem
/// (`duxit/invalid-ignore`, which cannot be ignored); a missing reason
/// makes the whole directive void.
fn apply_directives(
    problems: Vec<Problem>,
    known: &BTreeSet<String>,
    rel: &str,
    src: &str,
    index: &LineIndex,
) -> FileResult {
    let mut out = FileResult::default();
    let mut active: Vec<(usize, &str, &str)> = Vec::new();
    // Only file types duxit parses have comment syntax we know.
    let found = match rel.rsplit_once('.').map(|(_, e)| e) {
        Some(ext) if EXTENSIONS.contains(&ext) => directives::parse(src, ext),
        _ => Vec::new(),
    };
    for d in &found {
        let text = &src[d.start..d.end];
        let mut invalid = |message: String| {
            out.problems.push(Problem::new(
                INVALID_IGNORE_RULE,
                Severity::Error,
                rel,
                index,
                d.start,
                d.end,
                message,
                text,
            ));
        };
        if d.rules.is_empty() {
            invalid(
                "`duxit-ignore` names no rule: write `duxit-ignore <rule-id>: <reason>`".into(),
            );
            continue;
        }
        let Some(reason) = &d.reason else {
            invalid(format!(
                "`duxit-ignore {}` has no reason, so it does not apply: write `duxit-ignore {}: <reason>`",
                d.rules.join(", "),
                d.rules.join(", ")
            ));
            continue;
        };
        for id in &d.rules {
            if known.contains(id) {
                active.push((d.target_line, id, reason));
            } else {
                invalid(format!(
                    "`duxit-ignore` names rule `{id}`, which is not loaded{}",
                    crate::plugins::hint(id)
                ));
            }
        }
    }
    for p in problems {
        let hit = active.iter().find(|(line, id, _)| {
            *line == p.line && *id == p.rule && p.rule != INVALID_IGNORE_RULE
        });
        match hit {
            Some((_, _, reason)) => out.suppressed.push(Suppressed {
                rule: p.rule,
                path: p.path,
                line: p.line,
                column: p.column,
                editor_column: p.editor_column,
                message: p.message,
                reason: reason.to_string(),
            }),
            None => out.problems.push(p),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn utf16_offsets_map_both_ways() {
        // "é" is 2 bytes, 1 unit; "😀" is 4 bytes, 2 units.
        let src = "aé😀b";
        let u = super::Utf16::new(src);
        assert_eq!([0, 1, 3, 7].map(|b| u.unit(b)), [0, 1, 2, 4]);
        assert_eq!(u.byte(4), Some(7));
        assert_eq!(u.byte(5), Some(8));
        assert_eq!(u.byte(3), None, "inside a surrogate pair");
        assert_eq!(u.byte(6), None, "past the end");
        assert_eq!(super::Utf16::new("ab").byte(1), Some(1));
        assert_eq!(super::Utf16::new("ab").byte(3), None, "past the end");
    }

    use super::*;

    #[test]
    fn fixes_skip_a_file_that_changed_after_the_check() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        std::fs::write(
            root.join(CONFIG_FILE),
            r#"{"plugins": ["@duxit/no-px", "@duxit/standard-rules", "@duxit/angular"]}"#,
        )
        .unwrap();
        std::fs::write(root.join("a.scss"), ".a { margin: 8px; }\n").unwrap();
        std::fs::write(root.join("b.scss"), ".b { margin: 8px; }\n").unwrap();
        let project = Project::load(&root).unwrap();
        let files = project.files(&[], &root).unwrap();
        let outcome = project.check_files(&files, Some(Phase::Ci)).unwrap();
        // An editor changes a.scss before the fix runs.
        std::fs::write(root.join("a.scss"), ".a { margin: 2em; }\n").unwrap();
        let (fixes, changed, stale) = project.apply_fixes(&outcome).unwrap();
        assert_eq!((fixes, changed), (1, 1));
        assert_eq!(stale, ["a.scss"]);
        let read = |f: &str| std::fs::read_to_string(root.join(f)).unwrap();
        assert_eq!(read("a.scss"), ".a { margin: 2em; }\n");
        assert_eq!(read("b.scss"), ".b { margin: 0.5rem; }\n");
    }

    #[test]
    fn missing_input_without_a_rule_path_cannot_be_baselined() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        let rule = Rule::parse(
            include_str!("../../../docs/examples/generated-tokens.md"),
            "tokens",
        )
        .unwrap();
        let config = Config::parse(r#"{"mode":"strict"}"#, CONFIG_FILE).unwrap();
        let files = ["a.scss", "b.scss"]
            .map(|name| (root.join(name), b".a { color: var(--app-ink); }".to_vec()));
        let mut project = Project::new(root, config, vec![rule]).unwrap();
        let outcome = project.check_contents(&files, None).unwrap();
        assert_eq!(outcome.problems.len(), 1);
        let p = &outcome.problems[0];
        assert_eq!(p.rule, builtin::MISSING_INPUT_RULE);
        assert_eq!(p.path, CONFIG_FILE);
        let mut baseline = Baseline::from_problems(&outcome.problems);
        assert!(baseline.problems.is_empty());
        baseline.problems.push(crate::baseline::Entry {
            rule: p.rule.clone(),
            path: p.path.clone(),
            fingerprint: p.fingerprint.clone(),
            count: 1,
            message: p.message.clone(),
        });
        project.baseline = Some(baseline);
        let result = project.check_contents(&files, Some(Phase::Ci)).unwrap();
        assert_eq!(result.baselined(), 0);
        assert!(result.problems[0].blocking);
    }
}
