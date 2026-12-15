//! Phase 0 parser spike: corpus loading, facts, comparison and timing.
//!
//! Every candidate parser gets an adapter that turns its tree into [`Fact`]s.
//! The harness compares those facts with the expected `.facts` files that
//! `scripts/corpus_facts.py` wrote next to each corpus file.

pub mod scss;
pub mod template;
pub mod ts;

use std::collections::BTreeMap;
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

/// What a candidate returns for one file.
#[derive(Debug, Default)]
pub struct Output {
    pub facts: Vec<Fact>,
    /// The parser reported a syntax error (it may still have recovered).
    pub error: bool,
    /// The parser gave no tree at all, or the adapter could not run.
    pub failed: bool,
}

/// A candidate parser for one language.
pub struct Candidate {
    pub language: Language,
    pub name: &'static str,
    pub krate: &'static str,
    /// Which fact kinds this adapter can produce. Others count as missing.
    pub note: &'static str,
    /// False when the adapter cannot report facts (only success and time).
    pub positions: bool,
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
pub struct CorpusFile {
    pub path: PathBuf,
    pub rel: String,
    pub src: String,
    pub expected: Vec<Fact>,
    pub expect_error: bool,
}

pub fn corpus_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus")
}

pub fn load_corpus(root: &Path, ext: &str) -> Vec<CorpusFile> {
    let mut paths = Vec::new();
    collect(root, ext, &mut paths);
    paths.sort();
    paths
        .into_iter()
        .map(|path| {
            let src = std::fs::read_to_string(&path).expect("read corpus file");
            let facts_path = PathBuf::from(format!("{}.facts", path.display()));
            // Files outside the synthetic corpus have no facts: success and time only.
            let facts_src = std::fs::read_to_string(&facts_path).unwrap_or_default();
            let mut expected = Vec::new();
            let mut expect_error = false;
            for line in facts_src
                .lines()
                .filter(|l| !l.starts_with('#') && !l.is_empty())
            {
                let mut parts = line.rsplitn(2, ' ');
                let lc = parts.next().unwrap_or_default();
                let mut kn = parts.next().unwrap_or_default().splitn(2, ' ');
                let kind = kn.next().unwrap_or_default();
                let name = kn.next().unwrap_or_default();
                if kind == "expect-error" {
                    expect_error = true;
                    continue;
                }
                let (l, c) = lc.split_once(':').expect("line:col");
                expected.push(Fact::new(
                    kind,
                    name,
                    (l.parse().unwrap(), c.parse().unwrap()),
                ));
            }
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .display()
                .to_string();
            CorpusFile {
                path,
                rel,
                src,
                expected,
                expect_error,
            }
        })
        .collect()
}

fn collect(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let name = entry.file_name();
        let skip = ["node_modules", "dist", "target", ".git", ".angular", ".nx"];
        if p.is_dir() && !skip.iter().any(|s| name == *s) {
            collect(&p, ext, out);
        } else if p.extension().is_some_and(|e| e == ext) {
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
}

pub fn compare(expected: &[Fact], actual: &[Fact], kinds: Option<&[&str]>) -> Score {
    let keep = |f: &&Fact| kinds.is_none_or(|k| k.contains(&f.kind.as_str()));
    let mut pool: BTreeMap<(&str, &str), Vec<&Fact>> = BTreeMap::new();
    for f in actual.iter().filter(keep) {
        pool.entry(f.key()).or_default().push(f);
    }
    let mut score = Score::default();
    let expected: Vec<&Fact> = expected.iter().filter(keep).collect();
    score.expected = expected.len();
    let mut unmatched = Vec::new();
    // Exact matches first, then same name at another position.
    for e in &expected {
        let bucket = pool.entry(e.key()).or_default();
        if let Some(i) = bucket
            .iter()
            .position(|a| a.line == e.line && a.col == e.col)
        {
            bucket.remove(i);
            score.exact += 1;
            score.found += 1;
        } else {
            unmatched.push(*e);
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
    score
}

/// Result of one candidate over the corpus.
#[derive(Debug, Default)]
pub struct Report {
    pub files: usize,
    pub valid_files: usize,
    /// Valid files parsed with no error reported.
    pub valid_ok: usize,
    pub malformed_files: usize,
    /// Malformed files where the parser reported an error and still gave a tree.
    pub malformed_recovered: usize,
    pub score: Score,
    /// Facts still found (any position) in malformed files.
    pub malformed_score: Score,
    pub per_kind: BTreeMap<String, (usize, usize, usize)>,
    pub times: Vec<Duration>,
    pub problems: Vec<String>,
}

impl Report {
    pub fn success_pct(&self) -> f64 {
        pct(self.valid_ok, self.valid_files)
    }
    pub fn found_pct(&self) -> f64 {
        pct(self.score.found, self.score.expected)
    }
    pub fn exact_pct(&self) -> f64 {
        pct(self.score.exact, self.score.expected)
    }
    pub fn malformed_found_pct(&self) -> f64 {
        pct(self.malformed_score.found, self.malformed_score.expected)
    }
    pub fn median_ms(&self) -> f64 {
        quantile(&self.times, 0.5)
    }
    pub fn p95_ms(&self) -> f64 {
        quantile(&self.times, 0.95)
    }
}

pub fn pct(a: usize, b: usize) -> f64 {
    if b == 0 {
        100.0
    } else {
        a as f64 * 100.0 / b as f64
    }
}

fn quantile(times: &[Duration], q: f64) -> f64 {
    if times.is_empty() {
        return 0.0;
    }
    let mut v: Vec<f64> = times.iter().map(|d| d.as_secs_f64() * 1000.0).collect();
    v.sort_by(|a, b| a.total_cmp(b));
    let idx = ((v.len() - 1) as f64 * q).round() as usize;
    v[idx]
}

/// Run one candidate on its corpus. `kinds` limits which facts count.
/// `iterations` controls timing: each file is parsed that many times and the
/// median time of that file is recorded.
pub fn evaluate(c: &Candidate, corpus: &[CorpusFile], iterations: usize) -> Report {
    let mut report = Report {
        files: corpus.len(),
        ..Report::default()
    };
    let mut per_kind: BTreeMap<String, (usize, usize, usize)> = BTreeMap::new();
    for file in corpus {
        let out =
            std::panic::catch_unwind(|| (c.facts)(&file.path, &file.src)).unwrap_or_else(|_| {
                Output {
                    failed: true,
                    ..Output::default()
                }
            });
        if file.expect_error {
            report.malformed_files += 1;
            if out.error && !out.failed {
                report.malformed_recovered += 1;
            }
            let s = compare(&file.expected, &out.facts, None);
            report.malformed_score.expected += s.expected;
            report.malformed_score.found += s.found;
            report.malformed_score.exact += s.exact;
        } else {
            report.valid_files += 1;
            if !out.error && !out.failed {
                report.valid_ok += 1;
            } else {
                report
                    .problems
                    .push(format!("{}: parse error on valid file", file.rel));
            }
            // Facts only count on valid files; malformed files are about recovery.
            let s = compare(&file.expected, &out.facts, None);
            for e in &file.expected {
                per_kind.entry(e.kind.clone()).or_default().0 += 1;
            }
            let mut missing_by_kind: BTreeMap<&str, usize> = BTreeMap::new();
            for m in &s.missing {
                *missing_by_kind.entry(m.kind.as_str()).or_default() += 1;
            }
            let mut wrong_by_kind: BTreeMap<&str, usize> = BTreeMap::new();
            for (e, _) in &s.wrong_pos {
                *wrong_by_kind.entry(e.kind.as_str()).or_default() += 1;
            }
            for (kind, entry) in per_kind.iter_mut() {
                let n = file.expected.iter().filter(|f| &f.kind == kind).count();
                let miss = missing_by_kind.get(kind.as_str()).copied().unwrap_or(0);
                let wrong = wrong_by_kind.get(kind.as_str()).copied().unwrap_or(0);
                entry.1 += n - miss;
                entry.2 += n - miss - wrong;
            }
            for m in &s.missing {
                report.problems.push(format!("{}: missing {m}", file.rel));
            }
            for (e, a) in &s.wrong_pos {
                report.problems.push(format!(
                    "{}: {e} reported at {}:{}",
                    file.rel, a.line, a.col
                ));
            }
            report.score.expected += s.expected;
            report.score.found += s.found;
            report.score.exact += s.exact;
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
    report.per_kind = per_kind;
    report
}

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

    /// Adds an `attr` fact, and an `i18n-id` fact when the attribute carries one.
    pub fn attr(&mut self, name: &str, value: Option<&str>, offset: usize) {
        self.add("attr", name, offset);
        if (name == "i18n" || name.starts_with("i18n-"))
            && let Some(id) = value
                .and_then(|v| v.split_once("@@"))
                .map(|(_, id)| id.trim())
        {
            self.add("i18n-id", id, offset);
        }
    }
}
