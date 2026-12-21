//! Cline workspace hooks. Cline executes a separate script for each event.
use super::{
    FIX_HINT, check_changed, edit_message, lexical, local_bin_depth, read_settings, save_file,
    shell_denial, write_denial,
};
use duxit_core::{Error, policy::Phase};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const DIR: &str = ".clinerules/hooks";

fn script(npm: bool) -> String {
    let prefix = match (npm, cfg!(windows)) {
        (false, _) => "",
        (true, true) => "npx.cmd --offline --no-install ",
        (true, false) => "npx --offline --no-install ",
    };
    if cfg!(windows) {
        format!("{prefix}duxit hook cline\nexit $LASTEXITCODE")
    } else {
        format!("#!/bin/sh\nexec {prefix}duxit hook cline")
    }
}

pub struct Setup {
    files: Vec<(PathBuf, Option<String>)>,
    script: String,
}

fn check_dirs(root: &Path) -> Result<(), Error> {
    for dir in [".clinerules", DIR] {
        match std::fs::symlink_metadata(root.join(dir)) {
            Ok(m) if m.is_dir() => (),
            Ok(_) => return Err(Error::new(format!("{dir} must be a regular directory"))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(Error::new(format!("{dir}: {e}"))),
        }
    }
    Ok(())
}

pub fn prepare(root: &Path) -> Result<Setup, Error> {
    check_dirs(root)?;
    let mut files = Vec::new();
    for event in ["PreToolUse", "PostToolUse"] {
        let mut path = root.join(DIR).join(event);
        if cfg!(windows) {
            path.set_extension("ps1");
        }
        let original = read_settings(&path)?;
        if let Some(text) = &original
            && ![false, true]
                .iter()
                .any(|npm| text.replace("\r\n", "\n") == format!("{}\n", script(*npm)))
        {
            return Err(Error::new(format!(
                "{} contains a custom Cline hook. Duxit will not overwrite it.",
                path.display()
            )));
        }
        files.push((path, original));
    }
    Ok(Setup {
        files,
        script: script(local_bin_depth(root).is_some()),
    })
}

impl Setup {
    pub fn install(&self, root: &Path) -> Result<bool, Error> {
        check_dirs(root)?;
        std::fs::create_dir_all(root.join(DIR)).map_err(|e| Error::new(format!("{DIR}: {e}")))?;
        for (path, original) in &self.files {
            if &read_settings(path)? != original {
                return Err(Error::new(
                    "Cline hooks changed during setup. Retry duxit init --agent cline.",
                ));
            }
        }
        let mut changed = false;
        for (path, original) in &self.files {
            if original.as_deref() == Some(&format!("{}\n", self.script)) {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let mode = std::fs::symlink_metadata(path)
                        .map_err(|e| Error::new(format!("{}: {e}", path.display())))?
                        .permissions()
                        .mode();
                    if mode & 0o100 != 0 {
                        continue;
                    }
                }
                #[cfg(not(unix))]
                continue;
            }
            save_file(path, &self.script, original, "--agent cline", true)?;
            changed = true;
        }
        Ok(changed)
    }
}

// Cline serializes nested parameters as JSON strings. A command may also
// be a structured executable and argv pair. Inspect each entry separately.
fn commands(args: &Value) -> Vec<String> {
    let raw = &args["commands"];
    let parsed = raw
        .as_str()
        .and_then(|s| serde_json::from_str::<Value>(s).ok());
    let entries = parsed.as_ref().unwrap_or(raw);
    let list = if raw.is_null() {
        std::slice::from_ref(args)
    } else if let Some(items) = entries.as_array() {
        items.as_slice()
    } else {
        std::slice::from_ref(entries)
    };
    list.iter()
        .filter_map(|item| {
            if let Some(s) = item.as_str() {
                return Some(s.to_owned());
            }
            let mut cmd = item["command"].as_str()?.to_owned();
            let decoded = item["args"]
                .as_str()
                .and_then(|s| serde_json::from_str::<Value>(s).ok());
            if let Some(argv) = decoded.as_ref().unwrap_or(&item["args"]).as_array() {
                for arg in argv.iter().filter_map(Value::as_str) {
                    cmd.push(' ');
                    cmd.push_str(arg);
                }
            }
            Some(cmd)
        })
        .collect()
}

pub(super) fn hook(input: &Value) -> Result<Value, Error> {
    let allow = json!({"cancel":false});
    let (before, event) = match input["hookName"].as_str() {
        Some("PreToolUse" | "tool_call") => (true, &input["preToolUse"]),
        Some("PostToolUse" | "tool_result") if input["postToolUse"]["success"] != false => {
            (false, &input["postToolUse"])
        }
        _ => return Ok(allow),
    };
    let cwd = std::env::current_dir().map_err(|e| Error::new(e.to_string()))?;
    // VS Code runs each workspace hook in its own root. workspaceRoots
    // lists every folder and does not identify which one owns the task.
    let ambiguous = input["workspaceRoots"]
        .as_array()
        .is_some_and(|roots| roots.len() > 1);
    let args = &event["parameters"];
    let deny = |reason: String| json!({"cancel":true,"errorMessage":reason});
    let paths = match event["toolName"].as_str().unwrap_or_default() {
        "editor" | "write_to_file" | "replace_in_file" => args["path"]
            .as_str()
            .map(|p| lexical(&cwd.join(p)))
            .into_iter()
            .collect(),
        "apply_patch" => super::codex::paths(
            &cwd,
            args["input"]
                .as_str()
                .or(args["patch"].as_str())
                .or(args.as_str())
                .unwrap_or_default(),
        ),
        "run_commands" | "execute_command" if before => {
            for cmd in commands(args) {
                let denial = if ambiguous {
                    super::blocked_command(&cmd)
                } else {
                    shell_denial(&cwd, &cmd)?
                };
                if let Some(reason) = denial {
                    return Ok(deny(reason));
                }
            }
            return Ok(allow);
        }
        "submit_and_exit" | "attempt_completion" if before => {
            // Cancellation ends the run. Cline has no automatic stop retry.
            if !ambiguous
                && super::git_text(&cwd, &["rev-parse", "--is-inside-work-tree"]).as_deref()
                    == Some("true")
                && let Some((report, blocking)) = check_changed(&cwd, Phase::Done)?
                && blocking > 0
            {
                return Ok(deny(format!(
                    "duxit: fix these before resuming.\n{report}{FIX_HINT}"
                )));
            }
            return Ok(allow);
        }
        _ => return Ok(allow),
    };
    if before {
        return Ok(write_denial(&cwd, &paths).map(deny).unwrap_or(allow));
    }
    if let Some(message) = edit_message(&cwd, paths)? {
        return Ok(json!({"cancel":false,"contextModification":message}));
    }
    Ok(allow)
}
