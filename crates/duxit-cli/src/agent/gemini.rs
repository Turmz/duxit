//! Gemini CLI project hooks, separate from the optional `.mcp.json` configuration.
use super::{local_bin_depth, read_settings, save_settings};
use duxit_core::Error;
use serde_json::{Value, json};
use std::path::Path;

const PATH_COMMAND: &str = "duxit hook gemini";
const NPM_COMMAND: &str = "npx --offline --no-install duxit hook gemini";
const FILE: &str = ".gemini/settings.json";

pub struct Setup {
    original: Option<String>,
    settings: Value,
    pub command: &'static str,
}

fn check_dir(root: &Path) -> Result<(), Error> {
    match std::fs::symlink_metadata(root.join(".gemini")) {
        Ok(m) if m.is_dir() => Ok(()),
        Ok(_) => Err(Error::new(".gemini must be a regular directory")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Error::new(format!(".gemini: {e}"))),
    }
}

/// Validate before init creates any project files. Leave unrelated settings,
/// matchers, hooks and user-defined commands untouched.
pub fn prepare(root: &Path) -> Result<Setup, Error> {
    check_dir(root)?;
    let original = read_settings(&root.join(FILE))?;
    let mut settings: Value = serde_json::from_str(original.as_deref().unwrap_or("{}"))
        .map_err(|e| Error::new(format!("{FILE}: {e}")))?;
    let hooks = settings
        .as_object_mut()
        .ok_or_else(|| Error::new(".gemini/settings.json must be an object"))?
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| Error::new(".gemini/settings.json: hooks must be an object"))?;
    let command = if local_bin_depth(root).is_some() {
        NPM_COMMAND
    } else {
        PATH_COMMAND
    };
    for (event, name, matcher, tools) in [
        (
            "BeforeTool",
            "duxit-before-tool",
            Some("write_file|replace|run_shell_command"),
            &["write_file", "replace", "run_shell_command"][..],
        ),
        (
            "AfterTool",
            "duxit-after-tool",
            Some("write_file|replace"),
            &["write_file", "replace"][..],
        ),
        ("AfterAgent", "duxit-after-agent", None, &[][..]),
    ] {
        let groups = hooks
            .entry(event)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or_else(|| Error::new(format!("{FILE}: hooks.{event} must be a list")))?;
        let mut found = false;
        for group in groups.iter_mut() {
            let handlers = group
                .get_mut("hooks")
                .and_then(Value::as_array_mut)
                .ok_or_else(|| {
                    Error::new(format!("{FILE}: each {event} group needs a hooks list"))
                })?;
            let mut has_ours = false;
            for handler in handlers {
                if handler["type"] == "command"
                    && matches!(
                        handler["command"].as_str(),
                        Some(PATH_COMMAND | NPM_COMMAND)
                    )
                {
                    handler["command"] = json!(command);
                    has_ours = true;
                    found = true;
                }
            }
            if has_ours
                && let Some(pattern) = matcher
                && !covers(group.get("matcher").and_then(Value::as_str), tools)
            {
                group["matcher"] = json!(pattern);
            }
        }
        if !found {
            let mut group = json!({"hooks":[{"name":name,"type":"command","command":command}]});
            if let Some(pattern) = matcher {
                group["matcher"] = json!(pattern);
            }
            groups.push(group);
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
        std::fs::create_dir_all(root.join(".gemini"))
            .map_err(|e| Error::new(format!(".gemini: {e}")))?;
        save_settings(
            &root.join(FILE),
            &self.settings,
            &self.original,
            "--agent gemini",
        )?;
        Ok(true)
    }
}

fn covers(have: Option<&str>, tools: &[&str]) -> bool {
    let Some(raw) = have else {
        return true;
    };
    if matches!(raw, "" | "*") {
        return true;
    }
    let stripped = raw.strip_prefix('^').unwrap_or(raw);
    let stripped = stripped.strip_suffix('$').unwrap_or(stripped);
    let stripped = stripped
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .unwrap_or(stripped);
    let parts: Vec<&str> = stripped.split('|').collect();
    tools.iter().all(|t| parts.contains(t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_settings_survive_setup() {
        for exists in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            std::fs::create_dir(root.join(".gemini")).unwrap();
            if exists {
                std::fs::write(root.join(FILE), "{}").unwrap();
            }
            let setup = prepare(root).unwrap();
            std::fs::write(root.join(FILE), r#"{"hooks":{}}"#).unwrap();
            assert!(
                setup
                    .install(root)
                    .unwrap_err()
                    .0
                    .contains("Retry duxit init --agent gemini")
            );
            assert_eq!(
                std::fs::read_to_string(root.join(FILE)).unwrap(),
                r#"{"hooks":{}}"#
            );
        }
    }

    #[test]
    fn held_lock_refuses_overwrite_without_changing_hooks() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join(".gemini")).unwrap();
        std::fs::write(root.join(FILE), "{}").unwrap();
        let setup = prepare(root).unwrap();
        let lock = root.join(".gemini/settings.json.lock");
        std::fs::write(&lock, "").unwrap();
        assert!(
            setup
                .install(root)
                .unwrap_err()
                .0
                .contains("Retry duxit init --agent gemini")
        );
        assert_eq!(std::fs::read_to_string(root.join(FILE)).unwrap(), "{}");
        std::fs::remove_file(&lock).unwrap();
        assert!(setup.install(root).unwrap());
        assert!(!lock.exists());
    }

    #[test]
    fn matcher_update_and_widening_do_not_duplicate() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join(".gemini")).unwrap();
        std::fs::write(
            root.join(FILE),
            r#"{"hooks":{
                "BeforeTool":[{"matcher":"write_file","hooks":[{"name":"duxit-before-tool","type":"command","command":"npx --offline --no-install duxit hook gemini"}]}],
                "AfterTool":[{"matcher":"write_file","hooks":[{"name":"duxit-after-tool","type":"command","command":"duxit hook gemini"}]}],
                "AfterAgent":[{"hooks":[{"name":"duxit-after-agent","type":"command","command":"duxit hook gemini"}]}]
            }}"#,
        )
        .unwrap();
        let setup = prepare(root).unwrap();
        assert!(setup.install(root).unwrap());
        let installed: Value =
            serde_json::from_str(&std::fs::read_to_string(root.join(FILE)).unwrap()).unwrap();
        for event in ["BeforeTool", "AfterTool", "AfterAgent"] {
            let list = installed["hooks"][event].as_array().unwrap();
            assert_eq!(list.len(), 1, "{event}: {installed}");
            assert_eq!(list[0]["hooks"][0]["command"], PATH_COMMAND);
        }
        assert_eq!(
            installed["hooks"]["BeforeTool"][0]["matcher"],
            "write_file|replace|run_shell_command"
        );
        assert_eq!(
            installed["hooks"]["AfterTool"][0]["matcher"],
            "write_file|replace"
        );
    }
}
