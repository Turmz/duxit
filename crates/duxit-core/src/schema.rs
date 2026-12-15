//! The embedded JSON schemas and validation against them.

use crate::{Error, Result};
use serde_json::Value;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy)]
pub enum Schema {
    /// `duxit.json`: `schema/config.v0.json`.
    Config,
    /// Rule front matter: `schema/rule.v0.json`.
    Rule,
}

impl Schema {
    pub fn source(self) -> &'static str {
        match self {
            Schema::Config => include_str!("../schema/config.v0.json"),
            Schema::Rule => include_str!("../schema/rule.v0.json"),
        }
    }

    fn validator(self) -> &'static jsonschema::Validator {
        static CONFIG: OnceLock<jsonschema::Validator> = OnceLock::new();
        static RULE: OnceLock<jsonschema::Validator> = OnceLock::new();
        let cell = match self {
            Schema::Config => &CONFIG,
            Schema::Rule => &RULE,
        };
        cell.get_or_init(|| {
            let schema: Value =
                serde_json::from_str(self.source()).expect("embedded schema is JSON");
            jsonschema::validator_for(&schema).expect("embedded schema is valid")
        })
    }

    /// Validate `value`. `what` names the file in error messages.
    pub fn validate(self, value: &Value, what: &str) -> Result<()> {
        let errors: Vec<String> = self
            .validator()
            .iter_errors(value)
            .map(|e| {
                let path = e.instance_path().to_string();
                let at = if path.is_empty() {
                    "(root)".to_string()
                } else {
                    path
                };
                format!("  {at}: {e}")
            })
            .collect();
        if errors.is_empty() {
            Ok(())
        } else {
            Err(Error::new(format!(
                "{what} does not match the schema:\n{}",
                errors.join("\n")
            )))
        }
    }
}
