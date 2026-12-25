//! Turn an OpenPurpose export into rule proposals. It reads one local file:
//! nothing here uses the network, and a person still accepts each rule.
//! See `docs/openpurpose.md`.

use crate::proposal::{PROPOSALS_DIR, hides_text, proposal_id, propose_new};
use crate::rule;
use crate::{Error, RULES_DIR, Result};
use serde::Deserialize;
use serde_json::json;
use std::path::Path;

// The parts of OpenPurpose's `ExportFile` (version 1) that matter here. Every
// `key` is an id that other rows refer to. People and history are not read.
#[derive(Deserialize)]
struct Export {
    format: String,
    version: u64,
    source: Source,
    organizations: Vec<Place>,
    projects: Vec<Place>,
    scopes: Vec<Place>,
    documents: Vec<Document>,
}

#[derive(Deserialize)]
struct Source {
    group: Group,
}

#[derive(Deserialize)]
struct Group {
    slug: String,
}

/// An organization, a project or a scope.
#[derive(Deserialize)]
struct Place {
    key: String,
    slug: String,
    organization: Option<String>,
    project: Option<String>,
    archived_at: Option<String>,
    /// Old slugs.
    #[serde(default)]
    aliases: Vec<String>,
    #[serde(default)]
    path_globs: Vec<String>,
    #[serde(default)]
    stacks: Vec<String>,
    /// Objects in a project, ids in a scope: only used to see if a scope has any.
    #[serde(default)]
    repositories: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct Document {
    organization: Option<String>,
    project: Option<String>,
    scope: Option<String>,
    kind: String,
    disabled_at: Option<String>,
    sections: Vec<Section>,
}

#[derive(Deserialize)]
struct Section {
    heading: String,
    body: String,
    archived_at: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Saved as a proposal.
    Proposed,
    /// Saved as a proposal. An active rule with other text has the same id.
    Update,
    /// The active rule or the pending proposal already has this text.
    Unchanged,
    /// Nothing was written, for this reason.
    Refused(String),
}

#[derive(Debug)]
pub struct Imported {
    pub rule: String,
    pub outcome: Outcome,
    /// Where the rule and its OpenPurpose scope may cover different files.
    pub notes: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Import {
    pub rules: Vec<Imported>,
    /// Guidelines and learnings for this project without a `check` block.
    pub guidance: usize,
}

fn find<'a>(places: &'a [Place], key: &Option<String>) -> Result<Option<&'a Place>> {
    let Some(key) = key else { return Ok(None) };
    let place = places.iter().find(|p| p.key == *key);
    place.map(Some).ok_or_else(|| {
        Error::new(format!(
            "the export refers to `{key}`, which it does not have"
        ))
    })
}

impl Place {
    fn called(&self, slug: &str) -> bool {
        self.slug == slug || self.aliases.iter().any(|a| a == slug)
    }
}

/// The project that `asked` names, as OpenPurpose finds it: `<organization>/<project>`
/// or only `<project>`, also with an old slug. Rules of one project must not
/// reach another, so more than one match is an error.
fn target<'a>(export: &'a Export, asked: Option<&str>) -> Result<(&'a Place, &'a Place)> {
    let mut all = Vec::new();
    for p in &export.projects {
        if let Some(org) = find(&export.organizations, &p.organization)? {
            all.push((org, p));
        }
    }
    let names = |list: &[(&Place, &Place)]| {
        let names: Vec<_> = list
            .iter()
            .map(|(org, p)| format!("{}/{}", org.slug, p.slug))
            .collect();
        names.join(", ")
    };
    let Some(asked) = asked.map(|a| a.trim().to_lowercase()) else {
        return Err(Error::new(format!(
            "name a project with --project; the export has: {}",
            names(&all)
        )));
    };
    let (org_slug, slug) = match asked.split_once('/') {
        Some((org, project)) => (Some(org), project),
        None => (None, asked.as_str()),
    };
    let found = |current: bool| -> Vec<_> {
        let is = |p: &Place, s: &str| if current { p.slug == s } else { p.called(s) };
        all.iter()
            .copied()
            .filter(|(org, p)| is(p, slug) && org_slug.is_none_or(|o| is(org, o)))
            .collect()
    };
    // A current slug wins over another project's old one.
    let mut matches = found(true);
    if matches.is_empty() {
        matches = found(false);
    }
    match matches[..] {
        [one] => Ok(one),
        [] => Err(Error::new(format!(
            "no project `{asked}`; the export has: {}",
            names(&all)
        ))),
        _ => Err(Error::new(format!(
            "`{asked}` can be: {}. Name one with --project",
            names(&matches)
        ))),
    }
}

/// Import the guidelines and learnings that apply to `project`
/// (`<organization>/<project>`) and hold a Duxit check.
pub fn openpurpose(root: &Path, text: &str, project: Option<&str>) -> Result<Import> {
    let export: Export = serde_json::from_str(text)
        .map_err(|e| Error::new(format!("not an OpenPurpose JSON export: {e}")))?;
    if export.format != "openpurpose-export" || export.version != 1 {
        return Err(Error::new(format!(
            "expected format `openpurpose-export` version 1, got `{}` version {}",
            export.format, export.version
        )));
    }
    let (org, target) = target(&export, project)?;
    let files = project_files(root)?;

    let mut import = Import::default();
    let mut found = Vec::new();
    for doc in &export.documents {
        if !matches!(doc.kind.as_str(), "guidelines" | "learnings") || doc.disabled_at.is_some() {
            continue;
        }
        let scope = find(&export.scopes, &doc.scope)?;
        let (doc_org, doc_project) = match scope {
            Some(s) if s.archived_at.is_some() => continue,
            Some(s) => (&s.organization, &s.project),
            None => (&doc.organization, &doc.project),
        };
        // `None` is every organization, or every project.
        if doc_org.as_ref().is_some_and(|o| *o != org.key)
            || doc_project.as_ref().is_some_and(|p| *p != target.key)
        {
            continue;
        }
        let owner = if doc_org.is_some() {
            &org.slug
        } else {
            &export.source.group.slug
        };
        for section in doc.sections.iter().filter(|s| s.archived_at.is_none()) {
            if !rule::has_check(&section.body) {
                import.guidance += 1;
                continue;
            }
            let rule = format!("{owner}/{}", slug(&section.heading));
            let globs = scope.map_or(&[][..], |s| &s.path_globs);
            // Kept until every id is known: two sections can give the same one.
            let text = markdown(&rule, globs, section);
            found.push((rule, text, scope.map_or(vec![], |s| notes(s, &files))));
        }
    }
    let ids: Vec<String> = found.iter().map(|(rule, ..)| rule.clone()).collect();
    for (rule, text, notes) in found {
        let outcome = if ids.iter().filter(|id| **id == rule).count() > 1 {
            Err(Error::new(
                "more than one section gives this ID. Rename the headings, so that each rule has its own",
            ))
        } else {
            text.and_then(|text| save(root, &rule, &text))
        };
        import.rules.push(Imported {
            rule,
            outcome: outcome.unwrap_or_else(|e| Outcome::Refused(e.to_string())),
            notes,
        });
    }
    Ok(import)
}

fn slug(heading: &str) -> String {
    let words: Vec<String> = heading
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    words.join("-")
}

/// The files that Duxit checks, relative to the root.
fn project_files(root: &Path) -> Result<Vec<String>> {
    let mut files = Vec::new();
    crate::engine::walk(root, &mut files, false)?;
    let rel = |f: std::path::PathBuf| {
        let rel = f.strip_prefix(root).unwrap_or(&f);
        rel.to_string_lossy().replace('\\', "/")
    };
    Ok(files.into_iter().map(rel).collect())
}

fn notes(scope: &Place, files: &[String]) -> Vec<String> {
    let mut notes = Vec::new();
    if !scope.stacks.is_empty() || !scope.repositories.is_empty() {
        notes.push("Its OpenPurpose scope is limited to some repositories or stacks. Check that it belongs here.".into());
    } else if scope.path_globs.is_empty() {
        notes.push(
            "Its OpenPurpose scope has no paths, so this rule applies to the whole project.".into(),
        );
    }
    if !scope.stacks.is_empty() && !scope.path_globs.is_empty() {
        notes.push("This rule covers only the paths of its scope. OpenPurpose also applies it to every file of a project with one of its stacks.".into());
    }
    for glob in &scope.path_globs {
        // A bad glob is refused with its rule.
        let set = crate::engine::globs(std::slice::from_ref(glob), "scope");
        if set.is_ok_and(|set| !files.iter().any(|f| set.is_match(f))) {
            notes.push(format!(
                "`{glob}` matches no file that Duxit checks here. Upper and lower case must match."
            ));
        }
    }
    notes
}

/// The rule file. The same section always gives the same text.
fn markdown(rule: &str, globs: &[String], section: &Section) -> Result<String> {
    // OpenPurpose's glob library supports these, and Duxit's reads them as text.
    if let Some(glob) = globs
        .iter()
        .find(|g| g.starts_with('!') || g.contains(['(', '[']))
    {
        return Err(Error::new(format!(
            "Duxit cannot use the path pattern `{glob}` of its scope. Write it without `!`, `(` and `[`. For a folder such as `[slug]`, use `*`"
        )));
    }
    let body = section.body.replace("\r\n", "\n");
    if section
        .heading
        .contains(|c: char| c.is_control() || hides_text(c))
        || body.contains(hides_text)
    {
        return Err(Error::new(
            "it has control or invisible characters, which can hide text from the person who reviews it",
        ));
    }
    // JSON strings and lists are valid YAML, so no value can add a field.
    let files = if globs.is_empty() {
        String::new()
    } else {
        format!("files: {}\n", json!(globs))
    };
    Ok(format!(
        "---\nid: {}\nseverity: warning\n{files}message: {}\n---\n{}\n",
        json!(rule),
        json!(section.heading),
        body.trim()
    ))
}

fn save(root: &Path, id: &str, text: &str) -> Result<Outcome> {
    let same = |path: &Path| {
        std::fs::read_to_string(path).is_ok_and(|old| old.replace("\r\n", "\n") == text)
    };
    let active = rule::load_dir(&root.join(RULES_DIR))?
        .into_iter()
        .find(|(_, r)| r.as_ref().is_ok_and(|r| r.id == id));
    // First: accepting other pending text would replace an up-to-date rule.
    let pending = format!("{PROPOSALS_DIR}/{}.md", proposal_id(id));
    if root.join(&pending).exists() {
        if same(&root.join(&pending)) {
            return Ok(Outcome::Unchanged);
        }
        return Err(Error::new(format!(
            "{pending} is pending with other text. Accept it or delete it, then import again"
        )));
    }
    if active.as_ref().is_some_and(|(path, _)| same(path)) {
        return Ok(Outcome::Unchanged);
    }
    let (_, test) = propose_new(root, text, "OpenPurpose section")?;
    if !test.ok() {
        return Err(Error::new(test.failures.join("; ")));
    }
    Ok(match active {
        Some(_) => Outcome::Update,
        None => Outcome::Proposed,
    })
}
