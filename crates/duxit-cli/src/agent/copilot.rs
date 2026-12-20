//! GitHub Copilot project hooks (version 1). Project commands run at the workspace root.
use super::{local_bin_depth, read_settings, save_settings};
use duxit_core::Error;
use serde_json::{Value, json};
use std::path::Path;

const FILE: &str = ".github/hooks/duxit.json";
const PATH_COMMAND: &str = "duxit hook copilot";
const NPM_COMMAND: &str = "npx --offline --no-install duxit hook copilot";

pub struct Setup {
    original: Option<String>,
    settings: Value,
    pub command: &'static str,
}

fn check_dir(root: &Path) -> Result<(), Error> {
    for folder in [".github", ".github/hooks"] {
        match std::fs::symlink_metadata(root.join(folder)) {
            Ok(m) if m.is_dir() => (),
            Ok(_) => return Err(Error::new(format!("{folder} must be a regular directory"))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(Error::new(format!("{folder}: {e}"))),
        }
    }
    Ok(())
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
    // PascalCase selects VS Code-compatible payloads in the Copilot runtime.
    for event in ["PreToolUse", "PostToolUse", "Stop"] {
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
            if handler["type"] == "command"
                && matches!(
                    handler["command"].as_str(),
                    Some(PATH_COMMAND | NPM_COMMAND)
                )
            {
                handler["command"] = json!(command);
                found = true;
            }
        }
        if !found {
            list.push(json!({"type":"command","command":command}));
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
        std::fs::create_dir_all(root.join(".github/hooks"))
            .map_err(|e| Error::new(format!(".github/hooks: {e}")))?;
        save_settings(
            &root.join(FILE),
            &self.settings,
            &self.original,
            "--agent copilot",
        )?;
        Ok(true)
    }
}

// Copilot CLI and the cloud agent read top-level fields. VS Code Local
// consumes the same fields within hookSpecificOutput.
pub(super) fn format_response(event: &str, reply: &mut Value) {
    if event == "Stop" && reply["decision"] == "block" {
        let mut specific = reply.clone();
        specific["hookEventName"] = json!("Stop");
        reply["hookSpecificOutput"] = specific;
    } else if let Some(fields) = reply["hookSpecificOutput"].as_object().cloned() {
        for (key, value) in fields {
            if key != "hookEventName" {
                reply[key] = value;
            }
        }
    }
}

pub(super) fn paths(cwd: &Path, tool: &str, args: &Value) -> Vec<std::path::PathBuf> {
    let path = |arg: &Value| {
        ["path", "file_path", "filePath", "notebookPath"]
            .iter()
            .find_map(|key| arg[*key].as_str())
            .map(|file| super::lexical(&cwd.join(file)))
    };
    match tool {
        "Write"
        | "MultiEdit"
        | "create"
        | "edit"
        | "create_file"
        | "replace_string_in_file"
        | "insert_edit_into_file"
        | "edit_notebook_file" => path(args).into_iter().collect(),
        "multi_replace_string_in_file" => args["replacements"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(path)
            .collect(),
        // PascalCase hooks also report apply_patch as Edit.
        "Edit" | "apply_patch" | "ApplyPatch" => {
            let mut paths = super::codex::paths(
                cwd,
                args["input"]
                    .as_str()
                    .or(args["patch"].as_str())
                    .or(args.as_str())
                    .unwrap_or_default(),
            );
            if let Some(file) = path(args)
                && !paths.contains(&file)
            {
                paths.push(file);
            }
            paths
        }
        _ => vec![],
    }
}
