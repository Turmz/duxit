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

/// Can `c` make a terminal show something else than the text? Escape codes,
/// a lone carriage return, characters that change the text direction, and
/// characters that show nothing. Not U+200D: normal emoji use it.
pub fn hides_text(c: char) -> bool {
    (c.is_control() && !matches!(c, '\n' | '\t'))
        || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        || matches!(c, '\u{61c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{feff}')
        // Invisible operators; tags and variation selectors that can spell text.
        || matches!(c, '\u{2060}'..='\u{2064}' | '\u{e0000}'..='\u{e0fff}')
}

/// Proposal `text` for a person to read, with those characters made visible.
pub fn visible(text: &str) -> String {
    let mut out = String::new();
    for c in text.replace("\r\n", "\n").chars() {
        if hides_text(c) {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
    out
}

/// Parse and test the rule in `text`. Only a rule whose fixtures pass is
/// written to `.duxit/proposals/<id>.md`. Returns the id and the test.
pub fn propose(root: &Path, text: &str, what: &str) -> Result<(String, RuleTest)> {
    let (id, test) = validate(text, what)?;
    if test.ok() {
        write(&root.join(&test.path), text)?;
    }
    Ok((id, test))
}

fn validate(text: &str, what: &str) -> Result<(String, RuleTest)> {
    let rule = Rule::parse(text, what)?;
    not_built_in(&rule.id)?;
    let id = proposal_id(&rule.id);
    let rel = format!("{PROPOSALS_DIR}/{id}.md");
    Ok((id, test_rule(rule, rel)))
}

/// Create a new proposal from an MCP client or an import. Never replace a pending draft
/// or follow a redirected proposal directory into the active rules.
/// The caller supplies the canonical project root.
pub fn propose_new(root: &Path, text: &str, what: &str) -> Result<(String, RuleTest)> {
    use std::io::Write;

    let (id, test) = validate(text, what)?;
    if !test.ok() {
        return Ok((id, test));
    }
    if dunce::canonicalize(root).as_deref().ok() != Some(root) {
        return Err(Error::new("proposal project root changed"));
    }
    let mut dir = root.to_path_buf();
    for part in Path::new(PROPOSALS_DIR) {
        dir.push(part);
        match std::fs::create_dir(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(Error::new(format!("{}: {e}", dir.display()))),
        }
        if !dir.is_dir() || dunce::canonicalize(&dir).as_ref().ok() != Some(&dir) {
            return Err(Error::new(format!(
                "expected a project directory at {}",
                dir.display()
            )));
        }
    }
    check_active_rules(&root.join(RULES_DIR), &dir)?;
    let path = dir.join(format!("{id}.md"));
    let error = |e: std::io::Error| Error::new(format!("{}: {e}", test.path));
    let mut draft = tempfile::NamedTempFile::new_in(&dir).map_err(error)?;
    draft.write_all(text.as_bytes()).map_err(error)?;
    draft.persist_noclobber(path).map_err(|e| error(e.error))?;
    Ok((id, test))
}

// The loader follows both directory and Markdown file links. A dangling
// link can become an active rule as soon as the new draft appears.
fn check_active_rules(rules: &Path, drafts: &Path) -> Result<()> {
    let error = |e| Error::new(format!("cannot verify {}: {e}", rules.display()));
    let active = match dunce::canonicalize(rules) {
        Ok(path) => path,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(error(e)),
    };
    if active == drafts {
        return Err(Error::new(format!(
            "{RULES_DIR} and {PROPOSALS_DIR} must be separate directories"
        )));
    }
    for entry in std::fs::read_dir(active).map_err(error)? {
        let path = entry.map_err(error)?.path();
        if path.extension().is_some_and(|ext| ext == "md") && !path.try_exists().map_err(error)? {
            return Err(Error::new(format!(
                "resolve the broken rule link at {} before proposing",
                path.display()
            )));
        }
    }
    Ok(())
}

fn not_built_in(rule_id: &str) -> Result<()> {
    let names: Vec<String> = crate::plugins::NAMES
        .iter()
        .map(|s| s.to_string())
        .collect();
    if crate::plugins::rules(&names)?
        .iter()
        .any(|r| r.id == rule_id)
    {
        return Err(Error::new(format!(
            "`{rule_id}` is a built-in rule: its severity, ignore and options are set in duxit.json, which a person edits"
        )));
    }
    Ok(())
}

/// The text of proposal `id`, for a person to read before `accept`.
pub fn read(root: &Path, id: &str) -> Result<String> {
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
    std::fs::read_to_string(&from).map_err(|e| Error::new(format!("{}: {e}", from.display())))
}

/// Move proposal `id` into `.duxit/rules/`, if its text is still `shown`
/// (what the person read).
pub fn accept(root: &Path, id: &str, shown: &str) -> Result<PathBuf> {
    let from = root.join(PROPOSALS_DIR).join(format!("{id}.md"));
    let text = read(root, id)?;
    if text != shown {
        return Err(Error::new(format!(
            "proposal `{id}` changed while you read it; run `duxit accept {id}` again"
        )));
    }
    let rule = Rule::parse(&text, &from.display().to_string())?;
    // The file may have been edited after `duxit propose`: its rule id
    // must still match its name, and it must not take over a built-in rule.
    if proposal_id(&rule.id) != id {
        return Err(Error::new(format!(
            "proposal `{id}` now holds rule `{}`; propose it again",
            rule.id
        )));
    }
    not_built_in(&rule.id)?;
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

    /// Accept what is there, as a person who read it.
    fn take(root: &Path, id: &str) -> Result<PathBuf> {
        accept(root, id, &read(root, id)?)
    }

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
        let to = take(dir.path(), &id).unwrap();
        assert_eq!(to, dir.path().join(".duxit/rules/no-marquee.md"));
        assert!(pending(dir.path()).unwrap().is_empty());
        // A second proposal for the same id replaces that file.
        let changed = RULE.replace("No marquee.", "No marquee, ever.");
        propose(dir.path(), &changed, "draft.md").unwrap();
        assert_eq!(take(dir.path(), &id).unwrap(), to);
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
        assert!(take(dir.path(), "../x").is_err());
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
        let to = take(dir.path(), "team--no-marquee").unwrap();
        assert_eq!(to, dir.path().join(".duxit/rules/team--no-marquee.md"));
        // Both names taken by other rules: refused, and nothing is overwritten.
        let third = RULE.replace("team/no-marquee", "third/x");
        std::fs::write(&to, &third).unwrap();
        propose(dir.path(), RULE, "draft.md").unwrap();
        let e = take(dir.path(), "team--no-marquee").unwrap_err();
        assert!(e.to_string().contains("rename one"), "{e}");
        assert_eq!(std::fs::read_to_string(&to).unwrap(), third);
        assert_eq!(pending(dir.path()).unwrap(), ["team--no-marquee"]);
    }

    #[test]
    fn an_edited_proposal_is_not_accepted() {
        let dir = project();
        let (id, _) = propose(dir.path(), RULE, "draft.md").unwrap();
        let shown = read(dir.path(), &id).unwrap();
        let path = dir.path().join(PROPOSALS_DIR).join(format!("{id}.md"));
        // Changed after the person read it.
        std::fs::write(&path, RULE.replace("No marquee.", "Weaker.")).unwrap();
        let e = accept(dir.path(), &id, &shown).unwrap_err();
        assert!(e.to_string().contains("changed while you read it"), "{e}");
        // Renamed to another rule id, or to a built-in one.
        for other in ["team/no-color", "duxit/no-px"] {
            std::fs::write(&path, RULE.replace("team/no-marquee", other)).unwrap();
            assert!(take(dir.path(), &id).is_err(), "{other}");
        }
        assert!(!dir.path().join(RULES_DIR).exists());
    }
}
