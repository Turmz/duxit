//! Rule proposals (PLAN.md decisions 5, 7 and 13): an agent may not edit
//! `.duxit/rules/`, so it writes a proposal; a person accepts it.

use crate::engine::Project;
use crate::rule::{self, Rule};
use crate::testing::{RuleTest, test_rule};
use crate::{Error, RULES_DIR, Result};
use std::path::{Path, PathBuf};

/// Where proposals wait, relative to the project root.
pub const PROPOSALS_DIR: &str = ".duxit/proposals";

/// The proposal id for a rule id: `team/no-x` → `team--no-x`.
pub fn proposal_id(rule_id: &str) -> String {
    rule_id.replace('/', "--")
}

/// Parse and test the rule in `text`. Only a rule whose fixtures pass is
/// written to `.duxit/proposals/<id>.md`. Returns the id and the test.
pub fn propose(root: &Path, text: &str, what: &str) -> Result<(String, RuleTest)> {
    let rule = Rule::parse(text, what)?;
    if crate::plugins::rules(
        &crate::plugins::NAMES
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>(),
    )?
    .iter()
    .any(|r| r.id == rule.id)
    {
        return Err(Error::new(format!(
            "`{}` is a built-in rule: its severity, ignore and options are set in duxit.json, which a person edits",
            rule.id
        )));
    }
    let id = proposal_id(&rule.id);
    let rel = format!("{PROPOSALS_DIR}/{id}.md");
    let test = test_rule(rule, rel.clone());
    if test.ok() {
        let path = root.join(&rel);
        write(&path, text)?;
    }
    Ok((id, test))
}

/// Move proposal `id` into `.duxit/rules/`: over the project rule with the
/// same rule id, else as `<name>.md`. Its fixtures must still pass and the
/// project must still load; otherwise nothing changes.
pub fn accept(root: &Path, id: &str) -> Result<PathBuf> {
    let from = root.join(PROPOSALS_DIR).join(format!("{id}.md"));
    if id.contains(['/', '\\']) || !from.is_file() {
        let mut ids = pending(root)?;
        if ids.is_empty() {
            ids.push("(none)".into());
        }
        return Err(Error::new(format!(
            "no proposal `{id}`; pending: {}",
            ids.join(", ")
        )));
    }
    let text = std::fs::read_to_string(&from)
        .map_err(|e| Error::new(format!("{}: {e}", from.display())))?;
    let rule = Rule::parse(&text, &from.display().to_string())?;
    let test = test_rule(rule.clone(), from.display().to_string());
    if !test.ok() {
        return Err(Error::new(format!(
            "proposal `{id}` fails its fixtures: {}",
            test.failures.join("; ")
        )));
    }
    let dir = root.join(RULES_DIR);
    let existing = rule::load_dir(&dir)?
        .into_iter()
        .find(|(_, r)| r.as_ref().is_ok_and(|r| r.id == rule.id))
        .map(|(p, _)| p);
    let to = match existing {
        Some(p) => p,
        None => {
            let name = rule.id.rsplit('/').next().unwrap_or(id);
            let p = dir.join(format!("{name}.md"));
            let alt = dir.join(format!("{id}.md"));
            if !p.exists() {
                p
            } else if !alt.exists() {
                alt
            } else {
                return Err(Error::new(format!(
                    "proposal `{id}` was not accepted: {} and {} hold other rules; rename one",
                    p.display(),
                    alt.display()
                )));
            }
        }
    };
    let old = std::fs::read_to_string(&to).ok();
    write(&to, &text)?;
    if let Err(e) = Project::load(root) {
        // Put the rules back as they were: a person must not end with a
        // project that no longer loads.
        let _ = match &old {
            Some(o) => std::fs::write(&to, o),
            None => std::fs::remove_file(&to),
        };
        return Err(Error::new(format!("proposal `{id}` was not accepted: {e}")));
    }
    std::fs::remove_file(&from).map_err(|e| Error::new(format!("{}: {e}", from.display())))?;
    Ok(to)
}

/// Pending proposal ids, sorted.
pub fn pending(root: &Path) -> Result<Vec<String>> {
    Ok(rule::load_dir(&root.join(PROPOSALS_DIR))?
        .into_iter()
        .filter_map(|(p, _)| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .collect())
}

fn write(path: &Path, text: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| Error::new(format!("{}: {e}", dir.display())))?;
    }
    std::fs::write(path, text).map_err(|e| Error::new(format!("{}: {e}", path.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULE: &str = "---\nid: team/no-marquee\nseverity: error\n---\nNo marquee.\n\n```check\ntemplate.element: marquee\n```\n\n```fail\n<marquee>x</marquee>\n```\n\n```pass\n<p>x</p>\n```\n";

    fn project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("duxit.json"), "{}").unwrap();
        dir
    }

    #[test]
    fn propose_then_accept_moves_the_rule() {
        let dir = project();
        let (id, test) = propose(dir.path(), RULE, "draft.md").unwrap();
        assert!(test.ok(), "{:?}", test.failures);
        assert_eq!(id, "team--no-marquee");
        assert_eq!(pending(dir.path()).unwrap(), ["team--no-marquee"]);
        let to = accept(dir.path(), &id).unwrap();
        assert_eq!(to, dir.path().join(".duxit/rules/no-marquee.md"));
        assert!(pending(dir.path()).unwrap().is_empty());
        // A second proposal for the same id replaces that file.
        let changed = RULE.replace("No marquee.", "No marquee, ever.");
        propose(dir.path(), &changed, "draft.md").unwrap();
        assert_eq!(accept(dir.path(), &id).unwrap(), to);
        assert!(std::fs::read_to_string(&to).unwrap().contains("ever"));
    }

    #[test]
    fn failing_fixtures_and_built_in_ids_are_not_proposed() {
        let dir = project();
        let bad = RULE.replace("<p>x</p>", "<marquee>y</marquee>");
        let (_, test) = propose(dir.path(), &bad, "draft.md").unwrap();
        assert!(!test.ok());
        assert!(pending(dir.path()).unwrap().is_empty());
        let builtin = RULE.replace("team/no-marquee", "duxit/no-px");
        assert!(propose(dir.path(), &builtin, "draft.md").is_err());
        assert!(accept(dir.path(), "../x").is_err());
    }

    #[test]
    fn accept_keeps_the_project_loading() {
        let dir = project();
        propose(dir.path(), RULE, "draft.md").unwrap();
        // A second rule file with the same name but another id: the
        // proposal goes next to it under its own id.
        std::fs::create_dir_all(dir.path().join(RULES_DIR)).unwrap();
        let other = RULE.replace("team/no-marquee", "other/no-marquee");
        std::fs::write(dir.path().join(".duxit/rules/no-marquee.md"), &other).unwrap();
        let to = accept(dir.path(), "team--no-marquee").unwrap();
        assert_eq!(to, dir.path().join(".duxit/rules/team--no-marquee.md"));
        // Both names taken by other rules: refused, and nothing is overwritten.
        let third = RULE.replace("team/no-marquee", "third/x");
        std::fs::write(&to, &third).unwrap();
        propose(dir.path(), RULE, "draft.md").unwrap();
        let e = accept(dir.path(), "team--no-marquee").unwrap_err();
        assert!(e.to_string().contains("rename one"), "{e}");
        assert_eq!(std::fs::read_to_string(&to).unwrap(), third);
        assert_eq!(pending(dir.path()).unwrap(), ["team--no-marquee"]);
    }
}
