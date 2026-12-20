//! Windsurf Cascade workspace hooks.
use super::{local_bin_depth, read_settings, save_settings};
use duxit_core::Error;
use serde_json::{Value, json};
use std::path::Path;

const LEGACY: &str = ".windsurf/hooks.json";
const CURRENT: &str = ".devin/hooks.json";
const PATH_COMMAND: &str = "duxit hook windsurf";
const NPM_COMMAND: &str = "npx --offline --no-install duxit hook windsurf";

pub struct Setup {
    pub file: &'static str,
    original: Option<String>,
    settings: Value,
    pub command: &'static str,
}

fn select_file(root: &Path) -> Result<&'static str, Error> {
    // Cascade reads both names. Avoid installing duplicate handlers when
    // a workspace already uses the newer Devin Desktop location.
    let mut selected = None;
    for file in [CURRENT, LEGACY] {
        let path = root.join(file);
        let dir = path.parent().unwrap();
        match std::fs::symlink_metadata(dir) {
            Ok(m) if m.is_dir() => (),
            Ok(_) => {
                return Err(Error::new(format!(
                    "{} must be a regular directory",
                    dir.display()
                )));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(Error::new(format!("{file}: {e}"))),
        }
        if read_settings(&path)?.is_some() && selected.replace(file).is_some() {
            return Err(Error::new(format!(
                "Found both {CURRENT} and {LEGACY}. Choose one Cascade hook file before setup."
            )));
        }
    }
    Ok(selected.unwrap_or(LEGACY))
}

pub fn prepare(root: &Path) -> Result<Setup, Error> {
    let file = select_file(root)?;
    let original = read_settings(&root.join(file))?;
    let mut settings: Value = serde_json::from_str(original.as_deref().unwrap_or("{}"))
        .map_err(|e| Error::new(format!("{file}: {e}")))?;
    let object = settings
        .as_object_mut()
        .ok_or_else(|| Error::new(format!("{file} must be an object")))?;
    let hooks = object
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| Error::new(format!("{file}: hooks must be an object")))?;
    let command = if local_bin_depth(root).is_some() {
        NPM_COMMAND
    } else {
        PATH_COMMAND
    };
    for event in ["pre_write_code", "post_write_code", "pre_run_command"] {
        let list = hooks
            .entry(event)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or_else(|| Error::new(format!("{file}: hooks.{event} must be a list")))?;
        let mut found = false;
        for handler in list.iter_mut() {
            if !handler.is_object() {
                return Err(Error::new(format!("{file}: invalid {event} handler")));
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
            list.push(json!({"command":command,"show_output":true}));
        }
    }
    Ok(Setup {
        file,
        original,
        settings,
        command,
    })
}

impl Setup {
    pub fn install(&self, root: &Path) -> Result<bool, Error> {
        let file = self.file;
        if select_file(root)? != file {
            return Err(Error::new(
                "Cascade hooks changed during setup. Retry duxit init --agent windsurf.",
            ));
        }
        if self
            .original
            .as_deref()
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .as_ref()
            == Some(&self.settings)
        {
            return Ok(false);
        }
        std::fs::create_dir_all(root.join(file).parent().unwrap())
            .map_err(|e| Error::new(format!("{file}: {e}")))?;
        save_settings(
            &root.join(file),
            &self.settings,
            &self.original,
            "--agent windsurf",
        )?;
        Ok(true)
    }
}

pub(super) fn hook(input: &Value) -> Result<Option<Value>, Error> {
    let info = &input["tool_info"];
    let event = input["agent_action_name"].as_str().unwrap_or_default();
    let normalized = match event {
        "pre_run_command" => {
            json!({"tool_name":"run_command","cwd":info["cwd"],"tool_input":{"command":info["command_line"]}})
        }
        "pre_write_code" => json!({"tool_input":{"file_path":info["file_path"]}}),
        "post_write_code" => {
            let Some(file) = info["file_path"].as_str() else {
                return Ok(None);
            };
            let cwd = std::env::current_dir().map_err(|e| Error::new(e.to_string()))?;
            return Ok(super::edit_message(&cwd, vec![cwd.join(file)])?.map(Value::String));
        }
        _ => return Ok(None),
    };
    super::handle(crate::Agent::Windsurf, "BeforeTool", &normalized)
}

// Cascade consumes an exit code and stderr for denials. Post-write text
// is for the editor output only and must never block the agent.
pub fn respond(out: Option<Value>) -> std::process::ExitCode {
    if let Some(reply) = out {
        if reply["decision"] == "deny"
            && let Some(reason) = reply["reason"].as_str()
        {
            eprintln!("{reason}");
            return std::process::ExitCode::from(2);
        }
        if let Some(advice) = reply.as_str() {
            println!("{advice}");
        }
    }
    std::process::ExitCode::SUCCESS
}
