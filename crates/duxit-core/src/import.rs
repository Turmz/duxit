//! Turn an OpenPurpose export into rule proposals. It reads one local file:
//! nothing here uses the network, and a person still accepts each rule.
//! See `docs/openpurpose.md`.

use crate::proposal::{PROPOSALS_DIR, proposal_id, propose_new};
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
    #[serde(default)]
    path_globs: Vec<String>,
    #[serde(default)]
    stacks: Vec<String>,
    #[serde(default)]
    repositories: Vec<String>,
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
    /// The scope also names repositories or stacks, which a rule cannot.
    pub narrower: bool,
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
    // Rules of one project must not reach another: never guess.
    let mut names = Vec::new();
    let mut target = None;
    for p in &export.projects {
        let Some(org) = find(&export.organizations, &p.organization)? else {
            continue;
        };
        let name = format!("{}/{}", org.slug, p.slug);
        if project == Some(name.as_str()) {
            target = Some((org, p));
        }
        names.push(name);
    }
    let (org, target) = target.ok_or_else(|| {
        let asked = project.map_or("name a project with --project".to_string(), |p| {
            format!("no project `{p}`")
        });
        Error::new(format!("{asked}; the export has: {}", names.join(", ")))
    })?;

    let mut import = Import::default();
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
            if !section.body.lines().any(|l| l.trim_end() == "```check") {
                import.guidance += 1;
                continue;
            }
            let rule = format!("{owner}/{}", slug(&section.heading));
            let globs = scope.map_or(&[][..], |s| &s.path_globs);
            let text = markdown(&rule, globs, section);
            let outcome =
                save(root, &rule, &text).unwrap_or_else(|e| Outcome::Refused(e.to_string()));
            import.rules.push(Imported {
                rule,
                outcome,
                narrower: scope.is_some_and(|s| !s.stacks.is_empty() || !s.repositories.is_empty()),
            });
        }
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

/// The rule file. The same section always gives the same text.
fn markdown(rule: &str, globs: &[String], section: &Section) -> String {
    // JSON strings and lists are valid YAML, so no value can add a field.
    let files = if globs.is_empty() {
        String::new()
    } else {
        format!("files: {}\n", json!(globs))
    };
    format!(
        "---\nid: {}\nseverity: warning\n{files}message: {}\n---\n{}\n",
        json!(rule),
        json!(section.heading),
        section.body.trim()
    )
    .replace("\r\n", "\n")
}

fn save(root: &Path, id: &str, text: &str) -> Result<Outcome> {
    let same = |path: &Path| {
        std::fs::read_to_string(path).is_ok_and(|old| old.replace("\r\n", "\n") == text)
    };
    let active = rule::load_dir(&root.join(RULES_DIR))?
        .into_iter()
        .find(|(_, r)| r.as_ref().is_ok_and(|r| r.id == id));
    if active.as_ref().is_some_and(|(path, _)| same(path)) {
        return Ok(Outcome::Unchanged);
    }
    let pending = format!("{PROPOSALS_DIR}/{}.md", proposal_id(id));
    if root.join(&pending).exists() {
        if same(&root.join(&pending)) {
            return Ok(Outcome::Unchanged);
        }
        return Err(Error::new(format!(
            "{pending} is pending with other text. Accept it or delete it, then import again"
        )));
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
