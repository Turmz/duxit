//! Read Markdown guidance only when an agent requests it. Reviews never
//! participate in rule evaluation, severity, or baseline matching.
use crate::{
    Error, Result,
    engine::{Project, globs},
    plugins, rule,
};
use std::{collections::BTreeSet, path::Path};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    id: String,
    files: rule::Globs,
}

#[derive(Default)]
struct Reviews {
    ids: BTreeSet<String>,
    text: String,
}

impl Reviews {
    fn add(&mut self, source: &str, text: &str, paths: &[&str]) -> Result<()> {
        let error = |why: &str| Error::new(format!("{source}: {why}"));
        let (yaml, body, _) =
            rule::split_front_matter(text).ok_or_else(|| error("missing review front matter"))?;
        let Header { id, files } = serde_saphyr::from_str(yaml)
            .map_err(|e| error(&format!("invalid review front matter: {e}")))?;
        if id.split('/').count() != 2
            || !id.split('/').all(|s| {
                !s.starts_with('-')
                    && !s.is_empty()
                    && s.bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            })
        {
            return Err(error("expected a review id like team/view-model"));
        }
        let files = files.into_vec();
        if files.is_empty() || files.iter().any(|g| g.trim().is_empty()) || body.trim().is_empty() {
            return Err(error("a review needs files globs and a Markdown body"));
        }
        let matcher = globs(&files, source)?;
        if !self.ids.insert(id.clone()) {
            return Err(error(&format!("duplicate review id `{id}`")));
        }
        if paths.iter().any(|path| matcher.is_match(path)) {
            self.text
                .push_str(&format!("\nReview questions ({id})\n{}\n", body.trim()));
        }
        Ok(())
    }

    fn file(&mut self, root: &Path, path: &Path, paths: &[&str]) -> Result<()> {
        let error = |e: std::io::Error| Error::new(format!("{}: {e}", path.display()));
        let file = path.canonicalize().map_err(error)?;
        if !file.starts_with(root.canonicalize().map_err(error)?) {
            return Err(Error::new(format!(
                "{}: review outside project or plugin",
                path.display()
            )));
        }
        self.add(
            &path.display().to_string(),
            &std::fs::read_to_string(file).map_err(error)?,
            paths,
        )
    }

    fn warn(&mut self, error: Error) {
        self.text
            .push_str(&format!("\nCould not load review questions: {error}\n"));
    }

    fn folder(&mut self, root: &Path, dir: &Path, paths: &[&str]) -> Result<()> {
        for path in rule::markdown_paths(dir)? {
            if let Err(error) = self.file(root, &path, paths) {
                self.warn(error);
            }
        }
        Ok(())
    }

    fn plugin(&mut self, project: &Project, name: &str, paths: &[&str]) -> Result<()> {
        if name == "@duxit/unslop" {
            let active: Vec<_> = paths
                .iter()
                .copied()
                .filter(|p| {
                    project
                        .rules
                        .iter()
                        .any(|r| r.rule.id.starts_with("unslop/") && r.applies_to(p))
                })
                .collect();
            self.add(
                "unslop-review.md",
                include_str!("../../../docs/unslop-review.md"),
                &active,
            )?;
        } else if !plugins::NAMES.contains(&name) {
            let (pkg, json) = plugins::package(&project.root, name)?;
            self.folder(&pkg, &plugins::review_folder(&pkg, &json)?, paths)?;
        }
        Ok(())
    }
}

/// Return each matching checklist once, even for a multi-file edit.
/// A broken checklist adds a warning without suppressing other guidance.
pub fn guidance(project: &Project, rels: &[String]) -> String {
    let paths: Vec<_> = rels
        .iter()
        .map(String::as_str)
        .filter(|p| !project.ignore.is_match(p))
        .collect();
    let mut reviews = Reviews::default();
    if let Err(error) = reviews.folder(&project.root, &project.root.join(".duxit/review"), &paths) {
        reviews.warn(error);
    }
    for name in &project.config.plugins {
        if let Err(error) = reviews.plugin(project, name, &paths) {
            reviews.warn(error);
        }
    }
    reviews.text
}
