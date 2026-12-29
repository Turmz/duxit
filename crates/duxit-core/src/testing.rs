//! `duxit test-rules`: run each rule's `fail` and `pass` fixtures.

use crate::builtin::{RULE_ERROR_RULE, SYNTAX_ERROR_RULE};
use crate::config::Config;
use crate::engine::{Project, check_source};
use crate::rule::{self, Expect, Rule, Severity};
use crate::{CONFIG_FILE, Error, RULES_DIR, Result};
use serde::Serialize;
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
    // Rules of the plugins the project turns on, then its own rules.
    let config_path = root.join(CONFIG_FILE);
    let mut found = Vec::new();
    if config_path.is_file() {
        found = crate::plugins::load_each(root, &Config::load(&config_path)?.plugins)?;
    }
    found.extend(rule::load_dir(&root.join(RULES_DIR))?);
    for (path, loaded) in found {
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

/// Run one rule's fixtures. Each runs in a new temporary project that has
/// the fixture's ` ```file ` blocks. Globs are not applied: a fixture is
/// always in scope.
pub fn test_rule(rule: Rule, path: String) -> RuleTest {
    let mut t = RuleTest {
        rule: rule.id.clone(),
        path,
        fail_fixtures: 0,
        pass_fixtures: 0,
        failures: Vec::new(),
    };
    for f in &rule.fixtures {
        let kind = match f.expect {
            Expect::Fail => {
                t.fail_fixtures += 1;
                "fail"
            }
            Expect::Pass => {
                t.pass_fixtures += 1;
                "pass"
            }
        };
        let problems = match run_fixture(&rule, &f.files, &f.lang, &f.code) {
            Ok(p) => p,
            Err(e) => {
                t.failures
                    .push(format!("line {}: `{kind}` fixture: {e}", f.line));
                continue;
            }
        };
        // A JS rule that fails must not count as "flagged".
        if let Some(p) = problems.iter().find(|p| p.rule == RULE_ERROR_RULE) {
            t.failures
                .push(format!("line {}: `{kind}` fixture: {}", f.line, p.message));
            continue;
        }
        if let Some(p) = problems.iter().find(|p| p.rule == SYNTAX_ERROR_RULE) {
            t.failures.push(format!(
                "line {}: `{kind}` fixture has a syntax error: {}",
                f.line, p.message
            ));
            continue;
        }
        let hits: Vec<String> = problems
            .iter()
            .filter(|p| p.rule == rule.id)
            .map(|p| format!("{}:{}", p.line, p.column))
            .collect();
        match f.expect {
            Expect::Fail if hits.is_empty() => t
                .failures
                .push(format!("line {}: `fail` fixture was not flagged", f.line)),
            Expect::Pass if !hits.is_empty() => t.failures.push(format!(
                "line {}: `pass` fixture was flagged at {}",
                f.line,
                hits.join(", ")
            )),
            _ => {}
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

/// Check one fixture in a temporary project with `files`, as `fixture.<lang>`.
fn run_fixture(
    rule: &Rule,
    files: &[(String, String)],
    lang: &str,
    code: &str,
) -> Result<Vec<crate::engine::Problem>> {
    let dir = tempfile::tempdir().map_err(|e| Error::new(format!("temporary folder: {e}")))?;
    let root = dir.path();
    let mut config = Config::default();
    for (rel, text) in files {
        let path = root.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| Error::new(format!("{rel}: {e}")))?;
        }
        std::fs::write(&path, text).map_err(|e| Error::new(format!("{rel}: {e}")))?;
        if rel == CONFIG_FILE {
            config = Config::parse(text, CONFIG_FILE)?;
        }
    }
    let project = Project::new(root.to_path_buf(), config, vec![rule.clone()])?;
    let Some(active) = project.rules.first() else {
        return Err(Error::new(
            "the rule is turned off in the fixture's duxit.json",
        ));
    };
    let missing = active.missing_inputs(&project.index);
    if !missing.is_empty() {
        let hints = missing
            .into_iter()
            .flat_map(|entry| entry.files)
            .map(|path| {
                if path.contains(['*', '?', '[', '{']) {
                    format!("a ```file <path> block matching {path}")
                } else {
                    format!("a ```file {path} block")
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
        return Err(Error::new(format!(
            "duxit/missing-input: add {hints} before this fixture"
        )));
    }
    let rel = format!("fixture.{lang}");
    let result = check_source(
        &[active],
        &project.known,
        &project.index,
        &rel,
        code,
        Some(Severity::Warning),
    );
    Ok(result.problems)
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
        let t = run(&format!("{HEAD}```pass\n<div>\n```\n"));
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
