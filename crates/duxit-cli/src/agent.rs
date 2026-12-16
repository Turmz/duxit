//! Claude Code integration (PLAN.md Phase 4): `duxit hook claude` and the
//! hook config `duxit init --agent claude` writes.

use duxit_core::baseline::BASELINE_FILE;
use duxit_core::engine::{EXTENSIONS, Project, find_root};
use duxit_core::policy::Phase;
use duxit_core::{CONFIG_FILE, Error, RULES_DIR, report};
use serde_json::{Value, json};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The command every hook entry runs.
pub const HOOK_COMMAND: &str = "duxit hook claude";
const FILE_TOOLS: &str = "Edit|Write|MultiEdit|NotebookEdit";

/// What a hook run prints on stdout. Claude Code reads it as JSON.
pub fn hook() -> Result<Option<Value>, Error> {
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|e| Error::new(format!("hook input: {e}")))?;
    let input: Value =
        serde_json::from_str(&input).map_err(|e| Error::new(format!("hook input: {e}")))?;
    let cwd = input["cwd"]
        .as_str()
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_default();
    let tool = input["tool_name"].as_str().unwrap_or_default();
    let file = input["tool_input"]["file_path"]
        .as_str()
        .or(input["tool_input"]["notebook_path"].as_str())
        .map(|f| canonical(&cwd.join(f)));
    match input["hook_event_name"].as_str().unwrap_or_default() {
        "PreToolUse" if tool == "Bash" => {
            let command = input["tool_input"]["command"].as_str().unwrap_or_default();
            if let Some(reason) = blocked_command(command) {
                return Ok(Some(deny(&reason)));
            }
            if !command.contains("git push") {
                return Ok(None);
            }
            let Some((report, blocking)) = check_changed(&cwd, Phase::Push)? else {
                return Ok(None);
            };
            Ok((blocking > 0)
                .then(|| deny(&format!("duxit: do not push yet.\n{report}{FIX_HINT}"))))
        }
        "PreToolUse" => {
            let Some(file) = file else { return Ok(None) };
            let Some(root) = project_root(&file) else {
                return Ok(None);
            };
            let rel = file
                .strip_prefix(&root)
                .unwrap_or(&file)
                .to_string_lossy()
                .replace('\\', "/");
            Ok(protected(&rel).then(|| {
                deny(&format!(
                    "duxit: agents may not edit {rel}. To change a rule, write the rule file \
                     somewhere else and run `duxit propose <file>`; a person accepts it with \
                     `duxit accept <id>`. Ask the person for changes to {CONFIG_FILE}, the baseline \
                     or the Claude Code settings."
                ))
            }))
        }
        "PostToolUse" => {
            let Some(file) = file else { return Ok(None) };
            let Some(root) = project_root(&file) else {
                return Ok(None);
            };
            let checkable = file
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| EXTENSIONS.contains(&e));
            if !checkable || !file.is_file() {
                return Ok(None);
            }
            let mut project = load(&root)?;
            project.load_baseline()?;
            let files = project.files(&[file], &root)?;
            let outcome = project.check_files(&files, Some(Phase::Edit))?;
            if outcome.problems.is_empty() {
                return Ok(None);
            }
            let rules = report::rule_info(&project);
            let text = report::text(&outcome, &rules, project.config.cap as usize);
            Ok(Some(json!({"hookSpecificOutput": {
                "hookEventName": "PostToolUse",
                "additionalContext": format!("duxit (advice, nothing blocks yet):\n{text}"),
            }})))
        }
        "Stop" => {
            let Some((report, blocking)) = check_changed(&cwd, Phase::Done)? else {
                return Ok(None);
            };
            if blocking == 0 {
                return Ok(None);
            }
            // Block once. If the agent stops again with problems left, it
            // could not fix them: let it stop and tell the person, so a
            // problem it may not work around cannot keep it looping.
            // `git push` and CI still block.
            if input["stop_hook_active"] == true {
                return Ok(Some(json!({"systemMessage": format!(
                    "duxit: the agent stopped with blocking problems left. `git push` and CI will refuse them.\n{report}"
                )})));
            }
            Ok((blocking > 0).then(|| {
                json!({"decision": "block", "reason": format!("duxit: not done yet.\n{report}{FIX_HINT}")})
            }))
        }
        _ => Ok(None),
    }
}

const FIX_HINT: &str = "\nFix these. If a rule is wrong, do not work around it: propose a change \
with `duxit propose <file>` and tell the person.";

fn deny(reason: &str) -> Value {
    json!({"hookSpecificOutput": {
        "hookEventName": "PreToolUse",
        "permissionDecision": "deny",
        "permissionDecisionReason": reason,
    }})
}

/// `path` with links resolved (macOS `/var` is `/private/var`), also when
/// the file does not exist yet: the nearest folder that exists is resolved.
fn canonical(path: &Path) -> PathBuf {
    path.ancestors()
        .find_map(|a| {
            let rest = path.strip_prefix(a).ok()?;
            let mut out = a.canonicalize().ok()?;
            // The part that does not exist yet: resolve `..` and `.` by
            // hand, or `new/../duxit.json` would hide a protected file.
            for c in rest.components() {
                match c {
                    std::path::Component::ParentDir => {
                        out.pop();
                    }
                    std::path::Component::Normal(n) => out.push(n),
                    _ => {}
                }
            }
            Some(out)
        })
        .unwrap_or_else(|| path.to_path_buf())
}

fn project_root(file: &Path) -> Option<PathBuf> {
    // The file may not exist yet (Write): look from the nearest folder that does.
    let dir = file.ancestors().skip(1).find(|d| d.is_dir())?;
    find_root(dir).ok()
}

fn load(root: &Path) -> Result<Project, Error> {
    let project = Project::load(root)?;
    for note in &project.notes {
        eprintln!("duxit: note: {note}");
    }
    Ok(project)
}

/// Check the changed files of the project around `cwd`. `None` when `cwd`
/// is not in a duxit project.
fn check_changed(cwd: &Path, phase: Phase) -> Result<Option<(String, usize)>, Error> {
    let Ok(root) = find_root(cwd) else {
        return Ok(None);
    };
    let changed = changed_files(&root)?;
    // An empty list would mean "the whole project" to `Project::files`.
    if changed.is_empty() {
        return Ok(None);
    }
    let mut project = load(&root)?;
    project.load_baseline()?;
    let files = project.files(&changed, &root)?;
    let outcome = project.check_files(&files, Some(phase))?;
    let rules = report::rule_info(&project);
    let text = report::text(&outcome, &rules, project.config.cap as usize);
    Ok(Some((text, outcome.blocking())))
}

/// Project-relative paths agents may not edit (decision 7).
/// At any depth: a nested `duxit.json` would start a project of its own,
/// with its own rules, for every file under it.
pub fn protected(rel: &str) -> bool {
    let parts: Vec<&str> = rel.split('/').collect();
    parts.last() == Some(&CONFIG_FILE)
        // The hooks live here; `disableAllHooks` in the local file turns them off.
        || parts.ends_with(&[".claude", "settings.json"])
        || parts.ends_with(&[".claude", "settings.local.json"])
        || parts.ends_with(&[".duxit", "baseline.json"])
        || parts
            .windows(3)
            .any(|w| w[0] == ".duxit" && w[1] == "rules")
}

/// Why a shell command is refused, if it is.
// shortcut: a text match, not a shell parser; it stops an agent that follows
// the rules by mistake, not one that hides a write. Upgrade with a real
// parser if agents get around it.
pub fn blocked_command(command: &str) -> Option<String> {
    for sub in ["accept", "baseline", "init"] {
        if command.contains(&format!("duxit {sub}")) {
            return Some(format!(
                "duxit: `duxit {sub}` is for a person, not an agent. Ask the person to run it."
            ));
        }
    }
    let names = [CONFIG_FILE, BASELINE_FILE, RULES_DIR, ".claude/settings"];
    let quiet = command
        .replace("2>&1", "")
        .replace(">&2", "")
        .replace("2>/dev/null", "");
    let writes = [
        ">",
        "sed -i",
        "perl -i",
        "rm ",
        "mv ",
        "cp ",
        "tee ",
        "truncate",
        "git checkout",
        "git restore",
    ];
    if names.iter().any(|n| quiet.contains(n)) && writes.iter().any(|w| quiet.contains(w)) {
        return Some(format!(
            "duxit: this command may change {CONFIG_FILE}, {RULES_DIR}/, {BASELINE_FILE} or \
             .claude/settings*.json, which \
             agents may not edit. Read them with the Read tool. To change a rule, run \
             `duxit propose <file>`."
        ));
    }
    None
}

/// Files changed against the upstream branch (or `HEAD`): commits not
/// pushed yet, staged and unstaged changes, and untracked files. Only files
/// duxit checks, under `root`.
pub fn changed_files(root: &Path) -> Result<Vec<PathBuf>, Error> {
    Ok(changed_paths(root)?
        .into_iter()
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| EXTENSIONS.contains(&e))
        })
        .collect())
}

/// Protected files (see `protected`) this branch changes or deletes,
/// relative to `root`. Empty outside git.
pub fn protected_changes(root: &Path) -> Vec<String> {
    let Ok(root) = root.canonicalize() else {
        return Vec::new();
    };
    changed_paths(&root)
        .unwrap_or_default()
        .iter()
        .filter_map(|p| p.strip_prefix(&root).ok())
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .filter(|rel| protected(rel))
        .collect()
}

/// Every changed path under `root`, deleted files included.
fn changed_paths(root: &Path) -> Result<Vec<PathBuf>, Error> {
    let git = |args: &[&str]| -> Option<String> {
        Command::new("git")
            .args(args)
            .current_dir(root)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
    };
    let top = git(&["rev-parse", "--show-toplevel"])
        .ok_or_else(|| Error::new("--changed needs a git repository"))?;
    let top = PathBuf::from(top.trim());
    // Without an upstream (a new branch before its first push), compare
    // with the default branch, so committed work is still checked.
    let base = [
        "@{upstream}",
        "origin/HEAD",
        "origin/main",
        "origin/master",
        "main",
        "master",
    ]
    .iter()
    .find_map(|b| git(&["merge-base", "HEAD", b]))
    .map(|s| s.trim().to_string())
    .unwrap_or_else(|| "HEAD".into());
    let mut names = String::new();
    for args in [
        &["diff", "-z", "--name-only", base.as_str()][..],
        // A repository with no commit yet has no HEAD: staged files.
        &["diff", "-z", "--name-only", "--cached"],
        &[
            "ls-files",
            "-z",
            "--others",
            "--exclude-standard",
            "--full-name",
        ],
    ] {
        names += &git(args).unwrap_or_default();
        names.push('\0');
    }
    let root = root.canonicalize().map_err(|e| Error::new(e.to_string()))?;
    let top = top.canonicalize().unwrap_or(top);
    let mut out: Vec<PathBuf> = names
        .split('\0')
        .filter(|n| !n.is_empty())
        .map(|n| top.join(n))
        .filter(|p| p.starts_with(&root))
        .collect();
    out.sort();
    out.dedup();
    Ok(out)
}

/// Add duxit's hooks to `.claude/settings.json` under `root`, keeping what
/// is there. Returns false when they were there already.
pub fn install_claude_hooks(root: &Path) -> Result<bool, Error> {
    let path = root.join(".claude/settings.json");
    let mut settings: Value = match std::fs::read_to_string(&path) {
        Ok(t) => {
            serde_json::from_str(&t).map_err(|e| Error::new(format!("{}: {e}", path.display())))?
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(e) => return Err(Error::new(format!("{}: {e}", path.display()))),
    };
    let hooks = settings
        .as_object_mut()
        .ok_or_else(|| Error::new(format!("{}: not a JSON object", path.display())))?
        .entry("hooks")
        .or_insert_with(|| json!({}));
    let hooks = hooks
        .as_object_mut()
        .ok_or_else(|| Error::new(format!("{}: `hooks` is not an object", path.display())))?;
    let mut added = false;
    for (event, matcher) in [
        ("PreToolUse", Some(format!("{FILE_TOOLS}|Bash"))),
        ("PostToolUse", Some(FILE_TOOLS.to_string())),
        ("Stop", None),
    ] {
        let list = hooks.entry(event).or_insert_with(|| json!([]));
        let Some(list) = list.as_array_mut() else {
            return Err(Error::new(format!(
                "{}: hooks.{event} is not a list",
                path.display()
            )));
        };
        let present = list.iter().any(|e| {
            e["hooks"]
                .as_array()
                .is_some_and(|h| h.iter().any(|h| h["command"] == HOOK_COMMAND))
        });
        if present {
            continue;
        }
        let mut entry = json!({"hooks": [{"type": "command", "command": HOOK_COMMAND}]});
        if let Some(m) = matcher {
            entry["matcher"] = json!(m);
        }
        list.push(entry);
        added = true;
    }
    if added {
        std::fs::create_dir_all(root.join(".claude"))
            .map_err(|e| Error::new(format!("{}: {e}", path.display())))?;
        let text = serde_json::to_string_pretty(&settings).expect("serializes") + "\n";
        std::fs::write(&path, text).map_err(|e| Error::new(format!("{}: {e}", path.display())))?;
    }
    Ok(added)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_paths_and_commands() {
        assert!(protected("duxit.json"));
        assert!(protected(".duxit/rules/a.md"));
        assert!(protected(".duxit/baseline.json"));
        assert!(!protected(".duxit/proposals/a.md"));
        assert!(!protected("src/duxit.json.ts"));
        assert!(protected("src/duxit.json"));
        assert!(protected("web/.duxit/rules/a.md"));
        assert!(protected("web/.duxit/baseline.json"));
        assert!(!protected("docs/.duxit/rules"));
        assert!(protected(".claude/settings.json"));
        assert!(protected(".claude/settings.local.json"));
        assert!(!protected(".claude/commands/a.md"));
        assert!(blocked_command("echo '{}' > .claude/settings.local.json").is_some());
        for bad in [
            "duxit accept x",
            "~/duxit/target/release/duxit baseline",
            "echo '{}' > duxit.json",
            "sed -i 's/error/off/' .duxit/rules/a.md",
            "rm .duxit/baseline.json",
        ] {
            assert!(blocked_command(bad).is_some(), "{bad}");
        }
        for ok in [
            "cat duxit.json 2>&1",
            "duxit check --phase done",
            "duxit propose /tmp/rule.md",
            "duxit explain duxit/no-px",
            "npm test > out.txt",
        ] {
            assert!(blocked_command(ok).is_none(), "{ok}");
        }
    }
}
