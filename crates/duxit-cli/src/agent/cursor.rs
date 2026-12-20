//! Cursor project hooks (version 1). Project commands run at the workspace root.
use super::{local_bin_depth, read_settings, save_settings};
use duxit_core::Error;
use serde_json::{Value, json};
use std::path::Path;

const FILE: &str = ".cursor/hooks.json";
const PATH_COMMAND: &str = "duxit hook cursor";
const NPM_COMMAND: &str = "npx --offline --no-install duxit hook cursor";

pub struct Setup {
    original: Option<String>,
    settings: Value,
    pub command: &'static str,
}

fn check_dir(root: &Path) -> Result<(), Error> {
    match std::fs::symlink_metadata(root.join(".cursor")) {
        Ok(m) if m.is_dir() => Ok(()),
        Ok(_) => Err(Error::new(".cursor must be a regular directory")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Error::new(format!(".cursor: {e}"))),
    }
}

pub fn prepare(root: &Path) -> Result<Setup, Error> {
    check_dir(root)?;
    let original = read_settings(&root.join(FILE))?;
    let mut settings: Value = serde_json::from_str(original.as_deref().unwrap_or("{}"))
        .map_err(|e| Error::new(format!("{FILE}: {e}")))?;
    let object = settings
        .as_object_mut()
        .ok_or_else(|| Error::new(format!("{FILE} must be an object")))?;
    if object.entry("version").or_insert(json!(1)) != &json!(1) {
        return Err(Error::new(format!("{FILE}: expected version 1")));
    }
    let hooks = object
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| Error::new(format!("{FILE}: hooks must be an object")))?;
    let command = if local_bin_depth(root).is_some() {
        NPM_COMMAND
    } else {
        PATH_COMMAND
    };
    for (event, matcher) in [
        ("preToolUse", Some("Write|Delete|StrReplace|Edit")),
        ("postToolUse", Some("Write|StrReplace|Edit")),
        ("beforeShellExecution", None),
        ("stop", None),
    ] {
        let list = hooks
            .entry(event)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or_else(|| Error::new(format!("{FILE}: hooks.{event} must be a list")))?;
        let mut found = false;
        for handler in list.iter_mut() {
            if !handler.is_object() {
                return Err(Error::new(format!("{FILE}: invalid {event} handler")));
            }
            if matches!(
                handler["command"].as_str(),
                Some(PATH_COMMAND | NPM_COMMAND)
            ) {
                handler["command"] = json!(command);
                found = true;
            }
        }
        if !found {
            let mut handler = json!({"command":command});
            if let Some(pattern) = matcher {
                handler["matcher"] = json!(pattern);
            }
            if event == "stop" {
                handler["loop_limit"] = json!(1);
            }
            list.push(handler);
        }
    }
    Ok(Setup {
        original,
        settings,
        command,
    })
}

impl Setup {
    pub fn install(&self, root: &Path) -> Result<bool, Error> {
        check_dir(root)?;
        if self
            .original
            .as_deref()
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .as_ref()
            == Some(&self.settings)
        {
            return Ok(false);
        }
        std::fs::create_dir_all(root.join(".cursor"))
            .map_err(|e| Error::new(format!(".cursor: {e}")))?;
        save_settings(
            &root.join(FILE),
            &self.settings,
            &self.original,
            "--agent cursor",
        )?;
        Ok(true)
    }
}
