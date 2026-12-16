//! Built-in rule plugins, compiled into the binary. A project turns one on
//! with `plugins` in `duxit.json`. npm plugins come in Phase 5.

use crate::Result;
use crate::rule::Rule;
use std::path::PathBuf;

/// The built-in plugins.
pub const NAMES: &[&str] = &["@duxit/angular"];

macro_rules! rule {
    ($file:literal) => {
        (
            "@duxit/angular",
            $file,
            include_str!(concat!("../plugins/angular/", $file)),
        )
    };
}

/// `(plugin, file name, text)` of every built-in rule.
pub const RULES: &[(&str, &str, &str)] = &[
    rule!("hover-needs-fallback.md"),
    rule!("i18n-id-exists.md"),
    rule!("no-join-comma.md"),
    rule!("no-legacy-control-flow.md"),
    rule!("no-menu-role-without-keys.md"),
    rule!("no-px.md"),
    rule!("no-restricted-import.md"),
    rule!("reduced-motion.md"),
];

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

/// Parse one built-in rule. Its path is `<plugin>/<file>`.
pub fn parse(plugin: &str, file: &str, text: &str) -> Result<Rule> {
    let path = format!("{plugin}/{file}");
    let mut rule = Rule::parse(text, &path)?;
    rule.path = Some(PathBuf::from(path));
    Ok(rule)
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
            assert_eq!(format!("duxit/{}", file.trim_end_matches(".md")), t.rule);
        }
        assert_eq!(ids.len(), 8);
        assert_eq!(rules(&["@duxit/angular".into()]).unwrap().len(), 8);
        assert!(rules(&["@acme/x".into()]).unwrap().is_empty());
    }
}
