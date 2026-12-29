//! Google Antigravity CLI project hooks.
use super::{local_bin_depth, read_settings, save_settings};
use duxit_core::Error;
use serde_json::{Value, json};
use std::path::Path;

const FILE: &str = ".agents/hooks.json";
const PATH_COMMAND: &str = "duxit hook antigravity";
const NPM_COMMAND: &str = "npx --offline --no-install duxit hook antigravity";

pub struct Setup {
    original: Option<String>,
    settings: Value,
    pub command: &'static str,
}

fn check_dir(root: &Path) -> Result<(), Error> {
    match std::fs::symlink_metadata(root.join(".agents")) {
        Ok(m) if m.is_dir() => Ok(()),
        Ok(_) => Err(Error::new(".agents must be a regular directory")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Error::new(format!(".agents: {e}"))),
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
    let command = if local_bin_depth(root).is_some() {
        NPM_COMMAND
    } else {
        PATH_COMMAND
    };
    // Only replace an exact previous installation. The name belongs to the project.
    if let Some(existing) = object.get("duxit")
        && existing != &handlers(PATH_COMMAND)
        && existing != &handlers(NPM_COMMAND)
    {
        return Err(Error::new(format!(
            "{FILE}: existing duxit entry is customized. Review it before setup."
        )));
    }
    object.insert("duxit".into(), handlers(command));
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
        std::fs::create_dir_all(root.join(".agents"))
            .map_err(|e| Error::new(format!(".agents: {e}")))?;
        save_settings(
            &root.join(FILE),
            &self.settings,
            &self.original,
            "--agent antigravity",
        )?;
        Ok(true)
    }
}

fn handlers(command: &str) -> Value {
    let handler = json!({"type":"command","command":command,"timeout":30});
    json!({
        "PreToolUse":[{"matcher":"*","hooks":[handler]}],
        "PreInvocation":[handler],
        "Stop":[handler]
    })
}

// agy sends event-specific fields instead of an event name. Only these
// three events are registered. Commands can start in .agents rather than cwd.
pub(super) fn hook(input: &Value) -> Result<Option<Value>, Error> {
    let dir = std::env::current_dir().map_err(|e| Error::new(e.to_string()))?;
    let root = if dir.ends_with(".agents") {
        dir.parent().unwrap_or(&dir)
    } else {
        input["workspacePaths"][0]
            .as_str()
            .map(Path::new)
            .unwrap_or(&dir)
    };
    if let Some(call) = input.get("toolCall") {
        let tool = call["name"].as_str().unwrap_or_default();
        let args = &call["args"];
        let mut cwd = root.to_owned();
        let mut normalized = json!({"tool_name":tool,"tool_input":{}});
        match tool {
            "run_command" => {
                normalized["tool_input"]["command"] = args["CommandLine"].clone();
                if let Some(path) = args["Cwd"].as_str() {
                    cwd = root.join(path);
                }
            }
            "write_to_file" | "replace_file_content" | "multi_replace_file_content" => {
                normalized["tool_input"]["file_path"] = args["TargetFile"].clone();
            }
            _ => return Ok(Some(json!({"decision":"allow"}))),
        }
        normalized["cwd"] = json!(cwd);
        return Ok(
            super::handle(crate::Agent::Antigravity, "BeforeTool", &normalized)?
                .or_else(|| Some(json!({"decision":"allow"}))),
        );
    }
    // Only advice and completion depend on a Git worktree. Keep file
    // protection active in projects initialized outside a repository.
    let stop = input.get("terminationReason").is_some();
    let advise = input["invocationNum"].as_u64().is_some_and(|n| n > 0);
    if !(stop || advise)
        || super::git_text(root, &["rev-parse", "--is-inside-work-tree"]).as_deref() != Some("true")
    {
        return Ok(None);
    }
    if stop {
        if input["terminationReason"] != "NO_TOOL_CALL"
            || input["continuationActive"] == true
            || input["executionNum"].as_u64() != Some(0)
            || input["error"].as_str().is_some_and(|s| !s.is_empty())
        {
            return Ok(None);
        }
        if let Some((report, blocking)) =
            super::check_changed(root, duxit_core::policy::Phase::Done)?
            && blocking > 0
        {
            return Ok(Some(
                json!({"decision":"continue","reason":format!("duxit: not done yet.\n{report}{}",super::FIX_HINT)}),
            ));
        }
    }
    // PostToolUse ignores output. Inject transient advice before the next
    // model invocation, without storing user code or a per-session queue.
    if advise
        && let Ok(project) = duxit_core::engine::find_root(root)
        && let Some(message) = super::edit_message(root, super::changed_files(&project)?)?
    {
        return Ok(Some(json!({"injectSteps":[{"ephemeralMessage":message}]})));
    }
    Ok(None)
}
