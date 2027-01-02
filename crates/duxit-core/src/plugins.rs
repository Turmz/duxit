//! Rule plugins. A project turns one on with `plugins` in `duxit.json`.
//! Built-in plugins are compiled into the binary; any other name is an npm
//! package in `node_modules` with rule files (see [`load`]).

use crate::rule::{self, Rule};
use crate::{CONFIG_FILE, Error, Result};
use std::path::{Path, PathBuf};

/// The built-in plugins.
pub const NAMES: &[&str] = &[
    "@duxit/angular",
    "@duxit/no-px",
    "@duxit/standard-rules",
    "@duxit/unslop",
];

macro_rules! rule {
    ($plugin:literal, $file:literal) => {
        (
            concat!("@duxit/", $plugin),
            $file,
            include_str!(concat!("../plugins/", $plugin, "/", $file)),
        )
    };
}

/// `(plugin, file name, text)` of every built-in rule.
pub const RULES: &[(&str, &str, &str)] = &[
    rule!("angular", "i18n-id-exists.md"),
    rule!("angular", "no-legacy-control-flow.md"),
    rule!("angular", "no-menu-role-without-keys.md"),
    rule!("no-px", "no-px.md"),
    rule!("standard-rules", "click-needs-button.md"),
    rule!("standard-rules", "hover-needs-fallback.md"),
    rule!("standard-rules", "i18n-attribute-exists.md"),
    rule!("standard-rules", "icon-button-name.md"),
    rule!("standard-rules", "img-alt.md"),
    rule!("standard-rules", "min-input-font-size.md"),
    rule!("standard-rules", "no-hidden-tabstop.md"),
    rule!("standard-rules", "no-javascript-url.md"),
    rule!("standard-rules", "no-join-comma.md"),
    rule!("standard-rules", "no-legacy-animations.md"),
    rule!("standard-rules", "no-nested-light-dark.md"),
    rule!("standard-rules", "no-obsolete-html.md"),
    rule!("standard-rules", "no-positive-tabindex.md"),
    rule!("standard-rules", "no-restricted-import.md"),
    rule!("standard-rules", "no-zoom-lock.md"),
    rule!("standard-rules", "reduced-motion.md"),
    rule!("unslop", "no-gradient-text.md"),
    rule!("unslop", "no-heavy-type.md"),
    rule!("unslop", "no-tracked-uppercase.md"),
    rule!("unslop", "no-transition-all.md"),
    rule!("unslop", "no-layout-animation.md"),
    rule!("unslop", "no-negative-small-tracking.md"),
    rule!("unslop", "no-text-glow.md"),
    rule!("unslop", "no-gradient-wordmark.md"),
    rule!("unslop", "no-animated-gradient.md"),
    rule!("unslop", "no-heading-shimmer.md"),
    rule!("unslop", "no-floating-decoration.md"),
    rule!("unslop", "no-breathing-glow.md"),
    rule!("unslop", "no-stretched-images.md"),
    rule!("unslop", "no-placeholder-links.md"),
    rule!("unslop", "no-decorative-gradient.md"),
    rule!("unslop", "no-colored-shadow.md"),
    rule!("unslop", "no-excessive-shadow.md"),
    rule!("unslop", "no-glassmorphism.md"),
    rule!("unslop", "no-neon-border.md"),
    rule!("unslop", "no-background-blob.md"),
    rule!("unslop", "no-excessive-font-families.md"),
    rule!("unslop", "no-excessive-font-weights.md"),
    rule!("unslop", "no-italic-heading.md"),
    rule!("unslop", "no-uppercase-heading.md"),
    rule!("unslop", "no-emoji-label.md"),
    rule!("unslop", "no-ai-buzzwords.md"),
    rule!("unslop", "no-decorative-sparkles.md"),
    rule!("unslop", "consistent-spacing.md"),
    rule!("unslop", "consistent-radius.md"),
    rule!("unslop", "consistent-control-height.md"),
    rule!("unslop", "no-excessive-pill.md"),
    rule!("unslop", "no-nested-card.md"),
    rule!("unslop", "no-excessive-divider.md"),
    rule!("unslop", "no-unnecessary-pulse.md"),
    rule!("unslop", "no-infinite-animation.md"),
    rule!("unslop", "no-excessive-duration.md"),
    rule!("unslop", "no-screen-height.md"),
    rule!("unslop", "no-arbitrary-z-index.md"),
    rule!("unslop", "visible-focus.md"),
];

/// The built-in plugin that has the rule `id`.
pub fn of(id: &str) -> Option<&'static str> {
    let line = format!("\nid: {id}\n");
    let (plugin, ..) = RULES.iter().find(|(_, _, text)| text.contains(&line))?;
    Some(plugin)
}

/// `; to load it, add ...` for a built-in rule that is not loaded.
pub fn hint(id: &str) -> String {
    of(id).map_or_else(String::new, |plugin| {
        format!("; to load it, add `{plugin}` to `plugins` in {CONFIG_FILE}")
    })
}

/// Parse the rules of every built-in plugin in `plugins`. Other names are
/// skipped (the project notes them).
pub fn rules(plugins: &[String]) -> Result<Vec<Rule>> {
    let mut out = Vec::new();
    for (plugin, file, text) in RULES {
        if plugins.iter().any(|p| p == plugin) {
            out.push(parse(plugin, file, text)?);
        }
    }
    Ok(out)
}

/// The rules of every plugin in `plugins`: built-in ones, and npm packages
/// found in `node_modules` in `root` or a folder above it. A package lists
/// its rule folder in `package.json` as `"duxit": {"rules": "rules"}`
/// (`rules/` by default). A plugin that is not installed is an error: its
/// rules must not quietly stop running.
pub fn load(root: &Path, plugins: &[String]) -> Result<Vec<Rule>> {
    load_each(root, plugins)?
        .into_iter()
        .map(|(_, r)| r)
        .collect()
}

/// Like [`load`], but each rule with its own result, so `test-rules` can
/// report every broken plugin rule. `Err` only for a plugin that cannot be
/// read at all.
pub fn load_each(root: &Path, plugins: &[String]) -> Result<Vec<(PathBuf, Result<Rule>)>> {
    let mut out: Vec<(PathBuf, Result<Rule>)> = rules(plugins)?
        .into_iter()
        .map(|r| (r.path.clone().unwrap_or_default(), Ok(r)))
        .collect();
    for name in plugins.iter().filter(|p| !NAMES.contains(&p.as_str())) {
        let (pkg, json) = package(root, name)?;
        let dir = folder(&pkg, &json, "rules")?;
        let found = rule::load_dir(&dir)?;
        if found.is_empty()
            && (!json["duxit"]["rules"].is_null()
                || rule::markdown_paths(&review_folder(&pkg, &json)?)?.is_empty())
        {
            return Err(Error::new(format!(
                "plugin `{name}` has no rule files in {}",
                dir.display()
            )));
        }
        for (path, r) in found {
            // `duxit/` ids belong to duxit itself.
            let r = r.and_then(|r| match r.id.starts_with("duxit/") {
                true => Err(Error::new(format!(
                    "{}: plugin rules may not use the `duxit/` prefix (`{}`)",
                    path.display(),
                    r.id
                ))),
                false => Ok(r),
            });
            out.push((path, r));
        }
    }
    Ok(out)
}

/// The web page of a built-in rule, from its path (`<plugin>/<file>`).
pub fn url(path: &str) -> Option<String> {
    let (plugin, file) = path.rsplit_once('/')?;
    RULES
        .iter()
        .any(|(p, f, _)| *p == plugin && *f == file)
        .then(|| {
            let dir = plugin.trim_start_matches("@duxit/");
            format!(
                "https://github.com/Turmz/duxit/blob/master/crates/duxit-core/plugins/{dir}/{file}"
            )
        })
}

/// Parse one built-in rule. Its path is `<plugin>/<file>`.
pub fn parse(plugin: &str, file: &str, text: &str) -> Result<Rule> {
    let path = format!("{plugin}/{file}");
    let mut rule = Rule::parse(text, &path)?;
    rule.path = Some(PathBuf::from(path));
    Ok(rule)
}

pub(crate) fn package(root: &Path, name: &str) -> Result<(PathBuf, serde_json::Value)> {
    let valid = !name.is_empty()
        && !name.contains(['\\', ':'])
        && name.split('/').count() <= 2
        && name
            .split('/')
            .all(|c| !c.is_empty() && c != "." && c != "..");
    let pkg = root
            .ancestors()
            .map(|d| d.join("node_modules").join(name))
            .find(|d| valid && d.join("package.json").is_file())
            .ok_or_else(|| {
                Error::new(format!(
                    "{CONFIG_FILE}: plugin `{name}` is not installed (no node_modules/{name}/package.json); run npm install, or remove it from `plugins` (built in: {})",
                    NAMES.join(", ")
                ))
            })?;
    let manifest = pkg.join("package.json");
    let json: serde_json::Value = std::fs::read_to_string(&manifest)
        .ok()
        .and_then(|t| serde_json::from_str(crate::no_bom(&t)).ok())
        .ok_or_else(|| Error::new(format!("{}: not valid JSON", manifest.display())))?;

    Ok((pkg, json))
}

fn folder(pkg: &Path, json: &serde_json::Value, key: &str) -> Result<PathBuf> {
    let manifest = pkg.join("package.json");
    let dir = json["duxit"][key].as_str().unwrap_or(key);
    if dir.contains(':')
        || dir.starts_with('\\')
        || dir.split(['/', '\\']).any(|c| c == "..")
        || Path::new(dir).is_absolute()
    {
        return Err(Error::new(format!(
            "{}: `duxit.{key}` must be a folder inside the package",
            manifest.display()
        )));
    }

    Ok(pkg.join(dir))
}

pub(crate) fn review_folder(pkg: &Path, json: &serde_json::Value) -> Result<PathBuf> {
    if json["duxit"]["review"].is_null() {
        return Ok(pkg.join(".duxit/review"));
    }
    if json["duxit"]["review"]
        .as_str()
        .is_none_or(|s| s.trim().is_empty())
    {
        return Err(Error::new(format!(
            "{}: `duxit.review` must name a folder",
            pkg.join("package.json").display()
        )));
    }
    folder(pkg, json, "review")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_built_in_rule_passes_its_fixtures() {
        let mut ids = Vec::new();
        for (plugin, file, text) in RULES {
            let rule = parse(plugin, file, text).unwrap();
            ids.push(rule.id.clone());
            let t = crate::testing::test_rule(rule, file.to_string());
            assert!(t.ok(), "{file}: {:?}", t.failures);
            let scope = if *plugin == "@duxit/unslop" {
                "unslop"
            } else {
                "duxit"
            };
            assert_eq!(format!("{scope}/{}", file.trim_end_matches(".md")), t.rule);
        }
        assert_eq!(ids.len(), RULES.len());
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), RULES.len(), "built-in rule IDs must be unique");
        assert_eq!(rules(&["@duxit/standard-rules".into()]).unwrap().len(), 16);
        assert_eq!(rules(&["@duxit/no-px".into()]).unwrap().len(), 1);
        assert_eq!(url("@duxit/standard-rules/i18n-id-exists.md"), None);
        assert!(
            url("@duxit/standard-rules/no-zoom-lock.md")
                .unwrap()
                .ends_with("/plugins/standard-rules/no-zoom-lock.md")
        );
        assert_eq!(rules(&["@duxit/angular".into()]).unwrap().len(), 3);
        assert!(rules(&["@acme/x".into()]).unwrap().is_empty());
        assert!(
            url("@duxit/angular/i18n-id-exists.md")
                .unwrap()
                .ends_with("/plugins/angular/i18n-id-exists.md")
        );
        assert_eq!(url("@duxit/angular/nope.md"), None);
    }
}
