//! Phase 0 parser spike: corpus loading, facts, comparison and timing.
//!
//! Every candidate parser gets an adapter that turns its tree into [`Fact`]s.
//! The harness compares those facts with the expected `.facts` files that
//! `scripts/corpus_facts.py` wrote next to each corpus file.

pub mod scss;
pub mod template;
pub mod ts;

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// One fact about a source file: a kind, a name and a 1-based line:col
/// (col counts chars, not bytes).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Fact {
    pub kind: String,
    pub name: String,
    pub line: u32,
    pub col: u32,
}

impl Fact {
    pub fn new(kind: impl Into<String>, name: impl Into<String>, lc: (u32, u32)) -> Self {
        Self {
            kind: kind.into(),
            name: name.into(),
            line: lc.0,
            col: lc.1,
        }
    }

    fn key(&self) -> (&str, &str) {
        (&self.kind, &self.name)
    }
}

impl std::fmt::Display for Fact {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {} {}:{}", self.kind, self.name, self.line, self.col)
    }
}

/// Maps byte offsets to 1-based line:col, where col counts chars.
pub struct LineIndex<'a> {
    src: &'a str,
    starts: Vec<usize>,
}

impl<'a> LineIndex<'a> {
    pub fn new(src: &'a str) -> Self {
        let mut starts = vec![0];
        starts.extend(src.match_indices('\n').map(|(i, _)| i + 1));
        Self { src, starts }
    }

    pub fn line_col(&self, offset: usize) -> (u32, u32) {
        let offset = offset.min(self.src.len());
        let line = self.starts.partition_point(|&s| s <= offset) - 1;
        let start = self.starts[line];
        let col = self
            .src
            .get(start..offset)
            .map_or(offset - start, |s| s.chars().count());
        (line as u32 + 1, col as u32 + 1)
    }
}

/// Outcome of one inline template inside a `.ts` host file.
#[derive(Clone, Copy, Debug, Default)]
pub struct TemplateOutcome {
    pub error: bool,
    pub failed: bool,
}

/// What a candidate returns for one file.
#[derive(Debug, Default)]
pub struct Output {
    pub facts: Vec<Fact>,
    /// The parser reported a syntax error (it may still have recovered).
    pub error: bool,
    /// The parser gave no tree at all, or the adapter could not run.
    pub failed: bool,
    /// Template candidates on a `.ts` file: one entry per inline template found.
    pub templates: Vec<TemplateOutcome>,
}

/// A candidate parser for one language.
pub struct Candidate {
    pub language: Language,
    pub name: &'static str,
    pub krate: &'static str,
    /// False when the adapter exposes no tree (no facts, no recovery data):
    /// only acceptance and time are measured.
    pub tree: bool,
    /// Parse only (used for timing).
    pub parse: fn(&str) -> bool,
    /// Parse and extract facts.
    pub facts: fn(&Path, &str) -> Output,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Language {
    TypeScript,
    Template,
    Scss,
}

impl Language {
    pub fn title(self) -> &'static str {
        match self {
            Language::TypeScript => "TypeScript",
            Language::Template => "Angular templates",
            Language::Scss => "SCSS",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Language::TypeScript => "ts",
            Language::Template => "html",
            Language::Scss => "scss",
        }
    }
}

pub fn candidates() -> Vec<Candidate> {
    let mut all = Vec::new();
    all.extend(ts::candidates());
    all.extend(template::candidates());
    all.extend(scss::candidates());
    all
}

/// One corpus file with its expected facts.
#[derive(Clone)]
pub struct CorpusFile {
    pub path: PathBuf,
    pub rel: String,
    pub src: String,
    /// False when there is no `.facts` file (e.g. `--corpus` on a real repo).
    pub has_facts: bool,
    pub expected: Vec<Fact>,
    pub expect_error: bool,
}

impl CorpusFile {
    /// Number of inline templates the oracle expects in a `.ts` file.
    pub fn expected_templates(&self) -> usize {
        self.expected
            .iter()
            .filter(|f| f.kind == "inline-template")
            .count()
    }
}

pub fn corpus_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus")
}

/// Load every `*.<ext>` file under `root`. Unreadable or non-UTF-8 files are
/// skipped with a warning; an unreadable root is an error.
pub fn load_corpus(root: &Path, ext: &str) -> Result<Vec<CorpusFile>, String> {
    if !root.is_dir() {
        return Err(format!(
            "corpus root {} is not a readable folder",
            root.display()
        ));
    }
    std::fs::read_dir(root).map_err(|e| format!("cannot read {}: {e}", root.display()))?;
    let mut paths = Vec::new();
    collect(root, ext, &mut paths);
    paths.sort();
    let mut files = Vec::new();
    for path in paths {
        let src = match std::fs::read(&path).map(String::from_utf8) {
            Ok(Ok(s)) => s,
            Ok(Err(_)) => {
                eprintln!("warning: skipped {} (not UTF-8)", path.display());
                continue;
            }
            Err(e) => {
                eprintln!("warning: skipped {} ({e})", path.display());
                continue;
            }
        };
        let facts_path = PathBuf::from(format!("{}.facts", path.display()));
        let facts_src = std::fs::read_to_string(&facts_path).ok();
        let (expected, expect_error) = parse_facts(facts_src.as_deref().unwrap_or_default());
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .display()
            .to_string();
        files.push(CorpusFile {
            path,
            rel,
            src,
            has_facts: facts_src.is_some(),
            expected,
            expect_error,
        });
    }
    Ok(files)
}

fn parse_facts(text: &str) -> (Vec<Fact>, bool) {
    let mut expected = Vec::new();
    let mut expect_error = false;
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let Some((head, lc)) = line.rsplit_once(' ') else {
            continue;
        };
        let (kind, name) = head.split_once(' ').unwrap_or((head, ""));
        if kind == "expect-error" {
            expect_error = true;
            continue;
        }
        let Some((l, c)) = lc.split_once(':') else {
            continue;
        };
        let (Ok(l), Ok(c)) = (l.parse(), c.parse()) else {
            continue;
        };
        expected.push(Fact::new(kind, name, (l, c)));
    }
    (expected, expect_error)
}

fn collect(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let skip = ["node_modules", "dist", "target", ".git", ".angular", ".nx"];
    for entry in entries.flatten() {
        // file_type() does not follow symlinks, so link cycles cannot loop.
        let Ok(ft) = entry.file_type() else { continue };
        let p = entry.path();
        if ft.is_dir() {
            if !skip.iter().any(|s| entry.file_name() == *s) {
                collect(&p, ext, out);
            }
        } else if ft.is_file() && p.extension().is_some_and(|e| e == ext) {
            out.push(p);
        }
    }
}

/// Comparison of one file's facts.
#[derive(Debug, Default, Clone)]
pub struct Score {
    pub expected: usize,
    /// Same kind and name (position ignored).
    pub found: usize,
    /// Same kind, name and line:col.
    pub exact: usize,
    pub missing: Vec<Fact>,
    pub wrong_pos: Vec<(Fact, Fact)>,
    /// Facts the candidate reported that the oracle does not expect.
    pub extra: Vec<Fact>,
}

impl Score {
    fn add(&mut self, other: Score) {
        self.expected += other.expected;
        self.found += other.found;
        self.exact += other.exact;
        self.missing.extend(other.missing);
        self.wrong_pos.extend(other.wrong_pos);
        self.extra.extend(other.extra);
    }
}

pub fn compare(expected: &[Fact], actual: &[Fact]) -> Score {
    let mut pool: BTreeMap<(&str, &str), Vec<&Fact>> = BTreeMap::new();
    for f in actual {
        pool.entry(f.key()).or_default().push(f);
    }
    let mut score = Score {
        expected: expected.len(),
        ..Score::default()
    };
    let mut unmatched = Vec::new();
    // Exact matches first, then same name at another position.
    for e in expected {
        let bucket = pool.entry(e.key()).or_default();
        if let Some(i) = bucket
            .iter()
            .position(|a| a.line == e.line && a.col == e.col)
        {
            bucket.remove(i);
            score.exact += 1;
            score.found += 1;
        } else {
            unmatched.push(e);
        }
    }
    for e in unmatched {
        let bucket = pool.entry(e.key()).or_default();
        if bucket.is_empty() {
            score.missing.push(e.clone());
        } else {
            let a = bucket.remove(0);
            score.found += 1;
            score.wrong_pos.push((e.clone(), a.clone()));
        }
    }
    score.extra = pool.into_values().flatten().cloned().collect();
    score.extra.sort();
    score
}

/// Per fact kind: expected, found, exact, extra.
#[derive(Debug, Default, Clone, Copy)]
pub struct KindCount {
    pub expected: usize,
    pub found: usize,
    pub exact: usize,
    pub extra: usize,
}

/// Result of one candidate over the corpus.
#[derive(Debug, Default)]
pub struct Report {
    pub files: usize,
    /// Files that have a `.facts` file.
    pub files_with_facts: usize,
    pub valid_files: usize,
    /// Valid files parsed with no error reported.
    pub valid_ok: usize,
    pub malformed_files: usize,
    /// Malformed files where the parser reported an error and still gave a tree.
    pub malformed_recovered: usize,
    /// Facts on valid files.
    pub score: Score,
    /// Facts still found (any position) in malformed files.
    pub malformed_score: Score,
    pub per_kind: BTreeMap<String, KindCount>,
    /// Inline templates: expected, parsed with no error, failed (not
    /// extracted, no tree, or error).
    pub templates_expected: usize,
    pub templates_ok: usize,
    /// Adapter panics (caught), by file.
    pub panics: Vec<String>,
    pub times: Vec<Duration>,
    pub problems: Vec<String>,
}

impl Report {
    pub fn success_pct(&self) -> Option<f64> {
        pct(self.valid_ok, self.valid_files)
    }
    pub fn found_pct(&self) -> Option<f64> {
        pct(self.score.found, self.score.expected)
    }
    pub fn exact_pct(&self) -> Option<f64> {
        pct(self.score.exact, self.score.expected)
    }
    pub fn malformed_found_pct(&self) -> Option<f64> {
        pct(self.malformed_score.found, self.malformed_score.expected)
    }
    pub fn median_ms(&self) -> Option<f64> {
        quantile(&self.times, 0.5)
    }
    pub fn p95_ms(&self) -> Option<f64> {
        quantile(&self.times, 0.95)
    }
}

/// `None` when there is nothing to measure (render it as `n/a`).
pub fn pct(a: usize, b: usize) -> Option<f64> {
    (b > 0).then_some(a as f64 * 100.0 / b as f64)
}

fn quantile(times: &[Duration], q: f64) -> Option<f64> {
    if times.is_empty() {
        return None;
    }
    let mut v: Vec<f64> = times.iter().map(|d| d.as_secs_f64() * 1000.0).collect();
    v.sort_by(|a, b| a.total_cmp(b));
    let idx = ((v.len() - 1) as f64 * q).round() as usize;
    Some(v[idx])
}

/// Run the candidate's fact adapter, catching panics.
fn run_facts(c: &Candidate, file: &CorpusFile) -> Result<Output, ()> {
    catch_unwind(AssertUnwindSafe(|| (c.facts)(&file.path, &file.src))).map_err(|_| ())
}

/// Run one candidate on its corpus. Each file is parsed `iterations` times
/// for timing; the file's median counts.
pub fn evaluate(c: &Candidate, corpus: &[CorpusFile], iterations: usize) -> Report {
    let mut report = Report {
        files: corpus.len(),
        ..Report::default()
    };
    for file in corpus {
        let out = match run_facts(c, file) {
            Ok(out) => out,
            Err(()) => {
                report.panics.push(file.rel.clone());
                report
                    .problems
                    .push(format!("{}: adapter panicked", file.rel));
                Output {
                    failed: true,
                    error: true,
                    ..Output::default()
                }
            }
        };
        if file.has_facts {
            report.files_with_facts += 1;
        }
        if file.expect_error {
            report.malformed_files += 1;
            if out.error && !out.failed {
                report.malformed_recovered += 1;
            }
            report
                .malformed_score
                .add(compare(&file.expected, &out.facts));
        } else {
            report.valid_files += 1;
            if !out.error && !out.failed {
                report.valid_ok += 1;
            } else {
                report
                    .problems
                    .push(format!("{}: parse error on valid file", file.rel));
            }
            if file.has_facts {
                let s = compare(&file.expected, &out.facts);
                tally(&mut report.per_kind, &file.expected, &s);
                for m in &s.missing {
                    report.problems.push(format!("{}: missing {m}", file.rel));
                }
                for (e, a) in &s.wrong_pos {
                    report.problems.push(format!(
                        "{}: {e} reported at {}:{}",
                        file.rel, a.line, a.col
                    ));
                }
                for x in &s.extra {
                    report.problems.push(format!("{}: extra {x}", file.rel));
                }
                report.score.add(s);
            }
        }
        if iterations > 0 {
            let mut t = Vec::with_capacity(iterations);
            for _ in 0..iterations {
                let start = Instant::now();
                std::hint::black_box((c.parse)(std::hint::black_box(&file.src)));
                t.push(start.elapsed());
            }
            t.sort();
            report.times.push(t[t.len() / 2]);
        }
    }
    report
}

/// Inline templates in `.ts` hosts. Counts each template, not each host:
/// a template the oracle expects but the host extraction does not yield is a
/// failure. Facts are scored on valid hosts only. Hosts without a `.facts`
/// file use the templates found in the source as the expected count.
pub fn evaluate_inline(c: &Candidate, hosts: &[CorpusFile]) -> Report {
    let mut report = Report {
        files: hosts.len(),
        ..Report::default()
    };
    for host in hosts {
        let expected = if host.has_facts {
            host.expected_templates()
        } else {
            ts::inline_templates(&host.src).len()
        };
        let out = match run_facts(c, host) {
            Ok(out) => out,
            Err(()) => {
                report.panics.push(host.rel.clone());
                report
                    .problems
                    .push(format!("{}: adapter panicked", host.rel));
                Output::default()
            }
        };
        report.templates_expected += expected;
        let ok = out
            .templates
            .iter()
            .filter(|t| !t.error && !t.failed)
            .count();
        report.templates_ok += ok.min(expected);
        if out.templates.len() < expected {
            report.problems.push(format!(
                "{}: {} of {expected} templates extracted",
                host.rel,
                out.templates.len()
            ));
        }
        if ok < out.templates.len() {
            report.problems.push(format!(
                "{}: {} template(s) with errors",
                host.rel,
                out.templates.len() - ok
            ));
        }
        if host.has_facts && !host.expect_error {
            report.files_with_facts += 1;
            let tpl: Vec<Fact> = host
                .expected
                .iter()
                .filter(|f| f.kind.starts_with("tpl-"))
                .cloned()
                .collect();
            let s = compare(&tpl, &out.facts);
            tally(&mut report.per_kind, &tpl, &s);
            for m in &s.missing {
                report.problems.push(format!("{}: missing {m}", host.rel));
            }
            for (e, a) in &s.wrong_pos {
                report.problems.push(format!(
                    "{}: {e} reported at {}:{}",
                    host.rel, a.line, a.col
                ));
            }
            for x in &s.extra {
                report.problems.push(format!("{}: extra {x}", host.rel));
            }
            report.score.add(s);
        }
    }
    report
}

fn tally(per_kind: &mut BTreeMap<String, KindCount>, expected: &[Fact], s: &Score) {
    for e in expected {
        let k = per_kind.entry(e.kind.clone()).or_default();
        k.expected += 1;
        k.found += 1;
        k.exact += 1;
    }
    for m in &s.missing {
        let k = per_kind.entry(m.kind.clone()).or_default();
        k.found -= 1;
        k.exact -= 1;
    }
    for (e, _) in &s.wrong_pos {
        per_kind.entry(e.kind.clone()).or_default().exact -= 1;
    }
    for x in &s.extra {
        per_kind.entry(x.kind.clone()).or_default().extra += 1;
    }
}

/// Template attributes whose static value the v0 rules read.
const VALUE_ATTRS: &[&str] = &["type", "role"];

/// Fact kinds the oracle accepts as blocks.
pub const BLOCK_KEYWORDS: &[&str] = &[
    "if",
    "else",
    "for",
    "empty",
    "switch",
    "case",
    "default",
    "defer",
    "placeholder",
    "loading",
    "error",
    "let",
];

/// Collects facts for an inline or external template, shifting positions by
/// a base byte offset into the host file.
pub struct Sink<'a> {
    pub index: &'a LineIndex<'a>,
    pub base: usize,
    pub prefix: &'static str,
    pub facts: Vec<Fact>,
}

impl<'a> Sink<'a> {
    pub fn new(index: &'a LineIndex<'a>, base: usize, prefix: &'static str) -> Self {
        Self {
            index,
            base,
            prefix,
            facts: Vec::new(),
        }
    }

    pub fn add(&mut self, kind: &str, name: &str, offset: usize) {
        let lc = self.index.line_col(self.base + offset);
        self.facts
            .push(Fact::new(format!("{}{kind}", self.prefix), name, lc));
    }

    /// Adds a block fact if `keyword` is a real block keyword.
    pub fn block(&mut self, keyword: &str, offset: usize) {
        if BLOCK_KEYWORDS.contains(&keyword) {
            self.add("block", keyword, offset);
        }
    }

    /// Adds an `attr` fact, an `i18n-id` fact when the attribute carries one,
    /// and an `attr-value` fact for a static `type` or `role`.
    pub fn attr(&mut self, name: &str, value: Option<&str>, offset: usize) {
        self.add("attr", name, offset);
        if (name == "i18n" || name.starts_with("i18n-"))
            && let Some(id) = value
                .and_then(|v| v.split_once("@@"))
                .map(|(_, id)| id.trim())
        {
            self.add("i18n-id", id, offset);
        }
        let lower = name.to_ascii_lowercase();
        if VALUE_ATTRS.contains(&lower.as_str())
            && let Some(v) = value.map(str::trim).filter(|v| !v.is_empty())
        {
            self.add("attr-value", &format!("{lower}={v}"), offset);
        }
    }
}
