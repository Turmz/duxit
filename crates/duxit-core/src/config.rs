//! `duxit.json`.

use crate::schema::Schema;
use crate::{Error, Result};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

/// The parsed `duxit.json`. It is checked against `schema/config.v0.json`
/// before it is read.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub mode: Mode,
    #[serde(default = "default_cap")]
    pub cap: u32,
    #[serde(default)]
    pub plugins: Vec<String>,
    /// Globs of files no rule checks (like ESLint `ignores`).
    #[serde(default)]
    pub ignore: Vec<String>,
    /// Traverse node_modules during discovery, subject to normal ignore rules.
    #[serde(default, rename = "includeNodeModules")]
    pub include_node_modules: bool,
    #[serde(default)]
    pub scss: ScssSettings,
    #[serde(default)]
    pub rules: BTreeMap<String, RuleSettings>,
}

/// `duxit.json` `scss`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScssSettings {
    #[serde(default)]
    pub load_paths: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Advisory,
    Strict,
}

fn default_cap() -> u32 {
    5
}

/// Settings for one rule in `duxit.json` `rules`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct RuleSettings {
    pub severity: Option<SeverityOverride>,
    #[serde(default)]
    pub ignore: Vec<String>,
    /// Rule options (for example `allow`). Used by rules from Phase 3.
    #[serde(flatten)]
    pub options: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SeverityOverride {
    Off,
    Warning,
    Error,
}

/// What `duxit init` writes.
pub fn init_config(angular: bool) -> String {
    let angular = if angular { r#", "@duxit/angular""# } else { "" };
    format!(
        r#"{{
  "$schema": "https://duxit.dev/schema/v0.json",
  "mode": "advisory",
  "cap": 5,
  "plugins": ["@duxit/standard-rules"{angular}],
  "rules": {{}}
}}
"#
    )
}

impl Config {
    /// Parse and validate `duxit.json` text. `what` names the file in errors.
    pub fn parse(text: &str, what: &str) -> Result<Self> {
        let mut value: serde_json::Value = serde_json::from_str(crate::no_bom(text))
            .map_err(|e| Error::new(format!("{what}: not valid JSON: {e}")))?;
        if value.get("packs").is_some() {
            return Err(Error::new(format!(
                "{what}: `packs` is now called `plugins`; rename the key"
            )));
        }
        Schema::Config.validate(&value, what)?;
        // `"off"` is short for `{"severity": "off"}`.
        if let Some(rules) = value.get_mut("rules").and_then(|r| r.as_object_mut()) {
            for settings in rules.values_mut().filter(|s| s.is_string()) {
                *settings = serde_json::json!({ "severity": settings.take() });
            }
        }
        serde_json::from_value(value).map_err(|e| Error::new(format!("{what}: {e}")))
    }

    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| Error::new(format!("{}: {e}", path.display())))?;
        Self::parse(&text, &path.display().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_config_is_valid() {
        let c = Config::parse(&init_config(false), "duxit.json").unwrap();
        assert_eq!(c.plugins, ["@duxit/standard-rules"]);
        let c = Config::parse(&init_config(true), "duxit.json").unwrap();
        assert_eq!(c.mode, Mode::Advisory);
        assert_eq!(c.cap, 5);
        assert_eq!(c.plugins, ["@duxit/standard-rules", "@duxit/angular"]);
        let c = Config::parse(r#"{"scss": {"loadPaths": ["libs/styles"]}}"#, "x").unwrap();
        assert_eq!(c.scss.load_paths, ["libs/styles"]);
    }

    #[test]
    fn reads_rule_settings_and_options() {
        let c = Config::parse(
            r#"{"rules": {"duxit/no-px": {"allow": ["1px"], "ignore": ["legacy/**"]},
                          "acme/x": {"severity": "off"}}}"#,
            "duxit.json",
        )
        .unwrap();
        assert_eq!(c.rules["duxit/no-px"].ignore, ["legacy/**"]);
        assert!(c.rules["duxit/no-px"].options.contains_key("allow"));
        assert_eq!(c.rules["acme/x"].severity, Some(SeverityOverride::Off));
    }

    #[test]
    fn rejects_schema_errors_with_paths() {
        let err = Config::parse(r#"{"mode": "loud", "cap": -1, "extra": 1}"#, "duxit.json")
            .unwrap_err()
            .0;
        assert!(err.contains("/mode"), "{err}");
        assert!(err.contains("/cap"), "{err}");
        assert!(err.contains("extra"), "{err}");
        let err = Config::parse(r#"{"rules": {"a/b": "loud", "a/c": 1}}"#, "x").unwrap_err();
        assert!(
            err.0.contains("/rules/a~1b: \"loud\" is not one of"),
            "{err}"
        );
        assert!(err.0.contains("/rules/a~1c: 1 is not of type"), "{err}");
        let err = Config::parse(r#"{"packs": []}"#, "duxit.json").unwrap_err();
        assert!(err.0.contains("`packs` is now called `plugins`"), "{err}");
        let err = Config::parse(r#"{"rules": {"NoScope": {}}}"#, "duxit.json").unwrap_err();
        assert!(err.0.contains("NoScope"), "{err}");
        assert!(
            Config::parse("{", "duxit.json")
                .unwrap_err()
                .0
                .contains("not valid JSON")
        );
    }
}
