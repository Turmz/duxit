//! OpenCode project plugin. The JS bridge only forwards local events and renders replies.
use super::{
    check_changed, edit_message, lexical, local_bin_depth, read_settings, save_file, shell_denial,
    write_denial,
};
use duxit_core::{Error, policy::Phase};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const FILE: &str = ".opencode/plugins/duxit.js";
const PLUGIN: &str = include_str!("opencode.js");

fn script(npm: bool) -> String {
    let plugin = PLUGIN.replace("\r\n", "\n");
    if npm {
        plugin.replacen("const npm = false", "const npm = true", 1)
    } else {
        plugin
    }
}

pub struct Setup {
    original: Option<String>,
    script: String,
}

fn check_dirs(root: &Path) -> Result<(), Error> {
    for dir in [".opencode", ".opencode/plugins"] {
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
    let original = read_settings(&root.join(FILE))?;
    if let Some(text) = &original {
        let normalized = text.replace("\r\n", "\n");
        if normalized != script(false) && normalized != script(true) {
            return Err(Error::new(format!(
                "{FILE} already contains a custom plugin. Duxit will not overwrite it."
            )));
        }
    }
    Ok(Setup {
        original,
        script: script(local_bin_depth(root).is_some()),
    })
}

impl Setup {
    pub fn install(&self, root: &Path) -> Result<bool, Error> {
        check_dirs(root)?;
        if self.original.as_ref() == Some(&self.script) {
            return Ok(false);
        }
        std::fs::create_dir_all(root.join(".opencode/plugins"))
            .map_err(|e| Error::new(format!("{FILE}: {e}")))?;
        save_file(
            &root.join(FILE),
            self.script.trim_end(),
            &self.original,
            "--agent opencode",
            false,
        )?;
        Ok(true)
    }
}

pub(super) fn hook(input: &Value) -> Result<Value, Error> {
    let cwd = std::env::current_dir().map_err(|e| Error::new(e.to_string()))?;
    let event = input["event"].as_str().unwrap_or_default();
    if event == "idle" {
        if super::git_text(&cwd, &["rev-parse", "--is-inside-work-tree"]).as_deref() == Some("true")
            && let Some((_, blocking)) = check_changed(&cwd, Phase::Done)?
            && blocking > 0
        {
            return Ok(
                json!({"warning":format!("{blocking} blocking findings remain. Run duxit check --changed for details.")}),
            );
        }
        return Ok(json!({}));
    }
    let args = &input["args"];
    let paths = match input["tool"].as_str().unwrap_or_default() {
        "bash" if event == "before" => {
            let dir = cwd.join(args["workdir"].as_str().unwrap_or("."));
            if let Some(reason) = shell_denial(&dir, args["command"].as_str().unwrap_or_default())?
            {
                return Ok(json!({"deny":reason}));
            }
            return Ok(json!({}));
        }
        "edit" | "write" | "multiedit" => args["filePath"]
            .as_str()
            .map(|p| lexical(&cwd.join(p)))
            .into_iter()
            .collect(),
        "apply_patch" => patch_paths(&cwd, args["patchText"].as_str().unwrap_or_default()),
        _ => return Ok(json!({})),
    };
    if event == "before"
        && let Some(reason) = write_denial(&cwd, &paths)
    {
        return Ok(json!({"deny":reason}));
    }
    if event == "after"
        && let Some(advice) = edit_message(&cwd, paths)?
    {
        return Ok(json!({"advice":advice}));
    }
    Ok(json!({}))
}

// OpenCode treats the first space as a context marker. Only trim the
// filename, and only accept a move immediately after an update header.
fn patch_paths(cwd: &Path, patch: &str) -> Vec<PathBuf> {
    let mut lines = patch
        .lines()
        .skip_while(|line| line.trim() != "*** Begin Patch")
        .skip(1)
        .take_while(|line| line.trim() != "*** End Patch")
        .peekable();
    let mut paths = Vec::new();
    while let Some(line) = lines.next() {
        let update = line.strip_prefix("*** Update File:");
        let Some(file) = update
            .or_else(|| line.strip_prefix("*** Add File:"))
            .or_else(|| line.strip_prefix("*** Delete File:"))
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        paths.push(lexical(&cwd.join(file)));
        if update.is_some()
            && let Some(dest) = lines
                .peek()
                .and_then(|line| line.strip_prefix("*** Move to:"))
                .map(str::trim)
                .filter(|s| !s.is_empty())
        {
            paths.push(lexical(&cwd.join(dest)));
            lines.next();
        }
    }
    paths
}
