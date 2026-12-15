//! Output: readable text (default) or JSON (`--format json`).

use crate::engine::Outcome;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Text,
    Json,
}

/// Text report: one line per problem, then a summary line.
pub fn text(outcome: &Outcome) -> String {
    let mut out = String::new();
    for p in &outcome.problems {
        out.push_str(&format!(
            "{}:{}:{}  {}  {}  {}\n",
            p.path, p.line, p.column, p.severity, p.rule, p.message
        ));
    }
    let files = plural(outcome.files, "file");
    if outcome.problems.is_empty() {
        out.push_str(&format!("No problems in {files}.\n"));
    } else {
        out.push_str(&format!(
            "{} ({}, {}) in {files}.\n",
            plural(outcome.problems.len(), "problem"),
            plural(outcome.errors(), "error"),
            plural(outcome.warnings(), "warning"),
        ));
    }
    out
}

#[derive(Serialize)]
struct JsonReport<'a> {
    version: &'static str,
    problems: &'a [crate::engine::Problem],
    summary: Summary,
}

#[derive(Serialize)]
struct Summary {
    files: usize,
    problems: usize,
    errors: usize,
    warnings: usize,
}

/// JSON report, for tools, CI and the agent hook.
pub fn json(outcome: &Outcome) -> String {
    let report = JsonReport {
        version: crate::VERSION,
        problems: &outcome.problems,
        summary: Summary {
            files: outcome.files,
            problems: outcome.problems.len(),
            errors: outcome.errors(),
            warnings: outcome.warnings(),
        },
    };
    serde_json::to_string_pretty(&report).expect("report serializes") + "\n"
}

pub fn plural(n: usize, word: &str) -> String {
    if n == 1 {
        format!("1 {word}")
    } else {
        format!("{n} {word}s")
    }
}
