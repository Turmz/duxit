//! Output: readable text (default) or JSON (`--format json`).
//!
//! Each problem gives the rule id, the location, a short "what", and once
//! per rule the "why" (the rule's prose) with a link to the rule. At most
//! `cap` problems are shown, most severe first, then "and N more".

use crate::builtin::{self, SYNTAX_ERROR_RULE};
use crate::engine::{Outcome, Problem, Project};
use crate::rule::Fix;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Text,
    Json,
}

/// The "why", link and fix kind of each rule, for reports.
#[derive(Debug, Clone, Default, Serialize)]
pub struct RuleInfo {
    pub why: String,
    pub link: String,
    pub fix: &'static str,
}

/// Rule info for every loaded rule and the built-in rules.
pub fn rule_info(project: &Project) -> BTreeMap<String, RuleInfo> {
    let mut map: BTreeMap<String, RuleInfo> = builtin::BUILTINS
        .iter()
        .map(|b| {
            (
                b.id.to_string(),
                RuleInfo {
                    why: b.why.into(),
                    link: b.link.into(),
                    fix: "none",
                },
            )
        })
        .collect();
    for r in &project.rules {
        let link = r
            .rule
            .path
            .as_ref()
            .map_or_else(String::new, |p| project.rel(p));
        map.insert(
            r.rule.id.clone(),
            RuleInfo {
                why: r.rule.prose.clone(),
                link,
                fix: match r.rule.fix {
                    Fix::None => "none",
                    Fix::Safe => "safe",
                    Fix::Patch => "patch",
                },
            },
        );
    }
    map
}

/// The first paragraph of the prose, on one line.
fn short_why(why: &str) -> String {
    why.split("\n\n")
        .next()
        .unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// How many of `len` items a cap of `cap` shows (`0`: all).
fn capped(len: usize, cap: usize) -> usize {
    if cap == 0 { len } else { cap.min(len) }
}

fn shown(outcome: &Outcome, cap: usize) -> &[Problem] {
    &outcome.problems[..capped(outcome.problems.len(), cap)]
}

fn label(p: &Problem) -> String {
    if p.baselined {
        format!("{} (baseline)", p.severity)
    } else {
        p.severity.to_string()
    }
}

/// Text report, with paths relative to the project root.
pub fn text(outcome: &Outcome, rules: &BTreeMap<String, RuleInfo>, cap: usize) -> String {
    text_with(outcome, rules, cap, &|rel| rel.to_string())
}

/// Text report; `show` turns a root-relative path (a problem's file, or a
/// rule file in `see:`) into what is printed.
pub fn text_with(
    outcome: &Outcome,
    rules: &BTreeMap<String, RuleInfo>,
    cap: usize,
    show: &dyn Fn(&str) -> String,
) -> String {
    let mut out = String::new();
    let shown = shown(outcome, cap);
    let mut explained = std::collections::BTreeSet::new();
    for p in shown {
        out.push_str(&format!(
            "{}:{}:{}  {}  {}\n  {}\n",
            show(&p.path),
            p.line,
            p.column,
            label(p),
            p.rule,
            p.message
        ));
        if let Some(fix) = &p.fix {
            out.push_str(&format!(
                "  fix: replace with `{fix}` (rerun the same check with --fix)\n"
            ));
        }
        if let Some(suggestion) = &p.suggestion {
            let [before, after] = suggestion.preview();
            out.push_str(&format!(
                "  {}\n    {before}\n    {after}\n",
                crate::engine::Suggestion::LABEL
            ));
        }
        if explained.insert(p.rule.as_str())
            && let Some(info) = rules.get(&p.rule)
        {
            let why = short_why(&info.why);
            if !why.is_empty() {
                out.push_str(&format!("  why: {why}\n"));
            }
            // Built-in rules (`@duxit/...`) and web links are not project files.
            if info.link.starts_with('@') || info.link.contains("://") {
                out.push_str(&format!("  see: {}\n", info.link));
            } else if !info.link.is_empty() {
                out.push_str(&format!("  see: {}\n", show(&info.link)));
            }
        }
    }
    let omitted = outcome.problems.len() - shown.len();
    if omitted > 0 {
        out.push_str(&format!(
            "...and {} more (showing {} of {}; use --cap 0 to see all)\n",
            omitted,
            shown.len(),
            outcome.problems.len()
        ));
    }
    if !outcome.suppressed.is_empty() {
        out.push_str(&format!(
            "Suppressed by duxit-ignore ({}):\n",
            outcome.suppressed.len()
        ));
        let n = capped(outcome.suppressed.len(), cap);
        for s in &outcome.suppressed[..n] {
            out.push_str(&format!(
                "  {}:{}  {}: {}\n",
                show(&s.path),
                s.line,
                s.rule,
                s.reason
            ));
        }
        if n < outcome.suppressed.len() {
            out.push_str(&format!("  ...and {} more\n", outcome.suppressed.len() - n));
        }
    }
    out.push_str(&summary_line(outcome));
    out
}

/// Why "no problems" may be wrong. Not capped. It names the setting that
/// blocks on this only where that would block.
pub fn not_fully_checked(o: &Outcome) -> Option<String> {
    let files = match o.not_fully_checked() {
        0 => return None,
        1 => "1 file was".to_string(),
        n => format!("{n} files were"),
    };
    let can_block = o.mode == crate::config::Mode::Strict
        && o.phase != Some(crate::policy::Phase::Edit)
        && o.problems.iter().any(|p| {
            p.rule == SYNTAX_ERROR_RULE
                && !p.baselined
                && p.rule_severity == crate::rule::Severity::Warning
        });
    let hint = if can_block {
        format!(". To block on this, set {SYNTAX_ERROR_RULE} to error in duxit.json")
    } else {
        String::new()
    };
    Some(format!("{files} not fully checked{hint}"))
}

/// The end of the text report: files not fully checked, then counts, mode and
/// phase on the last line.
pub fn summary_line(o: &Outcome) -> String {
    let files = plural(o.files, "file");
    let mut s = if o.problems.is_empty() {
        format!("No problems in {files}")
    } else {
        let mut parts = vec![plural(o.errors(), "error"), plural(o.warnings(), "warning")];
        if o.baselined() > 0 {
            parts.push(format!("{} baselined", o.baselined()));
        }
        format!(
            "{} ({}) in {files}",
            plural(o.problems.len(), "problem"),
            parts.join(", ")
        )
    };
    if let Some(phase) = o.phase {
        s.push_str(&format!(
            ". Mode {}, phase {}",
            match o.mode {
                crate::config::Mode::Advisory => "advisory",
                crate::config::Mode::Strict => "strict",
            },
            phase.as_str()
        ));
        let blocking = o.blocking();
        if blocking > 0 {
            s.push_str(&format!(": {blocking} blocking"));
        } else if o.errors() > 0 {
            s.push_str(": nothing blocks now; new errors block at done, push and ci");
        }
    }
    s.push_str(".\n");
    match not_fully_checked(o) {
        Some(note) => format!("{note}.\n{s}"),
        None => s,
    }
}

#[derive(Serialize)]
struct JsonReport<'a> {
    version: &'static str,
    mode: &'static str,
    phase: Option<&'static str>,
    problems: &'a [Problem],
    suppressed: &'a [crate::engine::Suppressed],
    /// "why", link and fix kind of each rule in `problems` and `suppressed`.
    rules: BTreeMap<&'a str, &'a RuleInfo>,
    #[serde(rename = "protectedChanges")]
    protected_changes: &'a [String],
    summary: Summary,
}

#[derive(Serialize)]
struct Summary {
    files: usize,
    problems: usize,
    shown: usize,
    omitted: usize,
    errors: usize,
    warnings: usize,
    blocking: usize,
    baselined: usize,
    suppressed: usize,
    #[serde(rename = "notFullyChecked")]
    not_fully_checked: usize,
}

/// JSON report, for tools, CI and the agent hook. `problems` is capped like
/// the text report; `summary` counts everything.
pub fn json(outcome: &Outcome, rules: &BTreeMap<String, RuleInfo>, cap: usize) -> String {
    let shown = shown(outcome, cap);
    let shown_suppressed = &outcome.suppressed[..capped(outcome.suppressed.len(), cap)];
    let used: BTreeMap<&str, &RuleInfo> = shown
        .iter()
        .map(|p| p.rule.as_str())
        .chain(shown_suppressed.iter().map(|s| s.rule.as_str()))
        .filter_map(|id| rules.get_key_value(id).map(|(k, v)| (k.as_str(), v)))
        .collect();
    let report = JsonReport {
        version: crate::VERSION,
        mode: match outcome.mode {
            crate::config::Mode::Advisory => "advisory",
            crate::config::Mode::Strict => "strict",
        },
        phase: outcome.phase.map(|p| p.as_str()),
        problems: shown,
        suppressed: shown_suppressed,
        rules: used,
        protected_changes: &outcome.protected_changes,
        summary: Summary {
            files: outcome.files,
            problems: outcome.problems.len(),
            shown: shown.len(),
            omitted: outcome.problems.len() - shown.len(),
            errors: outcome.errors(),
            warnings: outcome.warnings(),
            blocking: outcome.blocking(),
            baselined: outcome.baselined(),
            suppressed: outcome.suppressed.len(),
            not_fully_checked: outcome.not_fully_checked(),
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
