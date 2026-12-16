//! `duxit test-rules`: run each rule's `fail` and `pass` fixtures.

use crate::builtin::SYNTAX_ERROR_RULE;
use crate::engine::{ActiveRule, check_source};
use crate::rule::{self, Expect, Rule, Severity};
use crate::{RULES_DIR, Result};
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::Path;

/// The result for one rule file.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleTest {
    /// The rule id, or the file name if the file did not load.
    pub rule: String,
    pub path: String,
    pub fail_fixtures: usize,
    pub pass_fixtures: usize,
    /// Empty when the rule passes.
    pub failures: Vec<String>,
}

impl RuleTest {
    pub fn ok(&self) -> bool {
        self.failures.is_empty()
    }
}

/// Test every rule file in `<root>/.duxit/rules`. Two files with the same
/// rule id both fail, because `duxit check` refuses to load them.
pub fn test_project(root: &Path) -> Result<Vec<RuleTest>> {
    let mut out: Vec<RuleTest> = Vec::new();
    for (path, loaded) in rule::load_dir(&root.join(RULES_DIR))? {
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        out.push(match loaded {
            Ok(rule) => test_rule(rule, rel),
            Err(e) => RuleTest {
                rule: path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                path: rel,
                fail_fixtures: 0,
                pass_fixtures: 0,
                failures: vec![e.0],
            },
        });
    }
    for t in &mut out {
        if crate::builtin::get(&t.rule).is_some() {
            t.failures.push(format!(
                "rule id `{}` is reserved for a built-in rule",
                t.rule
            ));
        }
    }
    for i in 0..out.len() {
        let dups: Vec<String> = out
            .iter()
            .enumerate()
            .filter(|(j, o)| *j != i && o.rule == out[i].rule)
            .map(|(_, o)| o.path.clone())
            .collect();
        if !dups.is_empty() {
            let msg = format!(
                "rule id `{}` is also defined in {}",
                out[i].rule,
                dups.join(", ")
            );
            out[i].failures.push(msg);
        }
    }
    Ok(out)
}

/// Run one rule's fixtures. Globs are not applied: a fixture is always in
/// scope.
pub fn test_rule(rule: Rule, path: String) -> RuleTest {
    let mut t = RuleTest {
        rule: rule.id.clone(),
        path,
        fail_fixtures: 0,
        pass_fixtures: 0,
        failures: Vec::new(),
    };
    let severity = rule.severity;
    let active = match ActiveRule::new(rule, severity, &[]) {
        Ok(a) => a,
        Err(e) => {
            t.failures.push(e.0);
            return t;
        }
    };
    for f in &active.rule.fixtures {
        let file = format!("fixture.{}", f.lang);
        let known = BTreeSet::from([active.rule.id.clone(), SYNTAX_ERROR_RULE.to_string()]);
        let problems =
            check_source(&[&active], &known, &file, &f.code, Some(Severity::Warning)).problems;
        let kind = match f.expect {
            Expect::Fail => "fail",
            Expect::Pass => "pass",
        };
        if let Some(p) = problems.iter().find(|p| p.rule == SYNTAX_ERROR_RULE) {
            t.failures.push(format!(
                "line {}: `{kind}` fixture has a syntax error: {}",
                f.line, p.message
            ));
            continue;
        }
        let hits = problems.iter().filter(|p| p.rule == active.rule.id).count();
        match f.expect {
            Expect::Fail => {
                t.fail_fixtures += 1;
                if hits == 0 {
                    t.failures
                        .push(format!("line {}: `fail` fixture was not flagged", f.line));
                }
            }
            Expect::Pass => {
                t.pass_fixtures += 1;
                if hits > 0 {
                    let at: Vec<String> = problems
                        .iter()
                        .filter(|p| p.rule == active.rule.id)
                        .map(|p| format!("{}:{}", p.line, p.column))
                        .collect();
                    t.failures.push(format!(
                        "line {}: `pass` fixture was flagged at {}",
                        f.line,
                        at.join(", ")
                    ));
                }
            }
        }
    }
    if t.fail_fixtures == 0 {
        t.failures.push("needs at least one ```fail fixture".into());
    }
    if t.pass_fixtures == 0 {
        t.failures.push("needs at least one ```pass fixture".into());
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str) -> RuleTest {
        test_rule(Rule::parse(text, "r.md").unwrap(), "r.md".into())
    }

    const HEAD: &str = "---\nid: acme/no-checkbox\nseverity: error\n---\nWhy.\n\n\
                        ```check\ntemplate.element: input[type=checkbox]\n```\n";

    #[test]
    fn duplicate_ids_fail_both_files() {
        let dir = tempfile::tempdir().unwrap();
        let rules = dir.path().join(RULES_DIR);
        std::fs::create_dir_all(&rules).unwrap();
        let text =
            format!("{HEAD}```fail\n<input type=\"checkbox\">\n```\n```pass\n<b></b>\n```\n");
        std::fs::write(rules.join("a.md"), &text).unwrap();
        std::fs::write(rules.join("b.md"), &text).unwrap();
        let results = test_project(dir.path()).unwrap();
        assert_eq!(results.len(), 2);
        assert_eq!(
            results[0].failures,
            ["rule id `acme/no-checkbox` is also defined in .duxit/rules/b.md"]
        );
        assert_eq!(
            results[1].failures,
            ["rule id `acme/no-checkbox` is also defined in .duxit/rules/a.md"]
        );
    }

    #[test]
    fn passing_rule() {
        let t = run(&format!(
            "{HEAD}```fail\n<input type=\"checkbox\">\n```\n\
             ```fail ts\n@Component({{ template: '<input type=checkbox>' }})\nclass A {{}}\n```\n\
             ```pass\n<ui-checkbox />\n```\n"
        ));
        assert!(t.ok(), "{:?}", t.failures);
        assert_eq!((t.fail_fixtures, t.pass_fixtures), (2, 1));
    }

    #[test]
    fn reports_each_failure() {
        let t = run(&format!(
            "{HEAD}```fail\n<ui-checkbox />\n```\n```pass\n<p><input type=\"checkbox\"></p>\n```\n"
        ));
        assert_eq!(
            t.failures,
            [
                "line 10: `fail` fixture was not flagged",
                "line 13: `pass` fixture was flagged at 1:4"
            ]
        );
        let t = run(&format!("{HEAD}```pass\n<p>\n```\n"));
        assert!(
            t.failures.iter().any(|f| f.contains("syntax error")),
            "{:?}",
            t.failures
        );
        assert!(
            t.failures.iter().any(|f| f.contains("```fail fixture")),
            "{:?}",
            t.failures
        );
    }
}
