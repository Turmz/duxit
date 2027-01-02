//! Shared coding agent project hook policy.
pub mod antigravity;
pub mod cline;
pub mod codex;
pub mod copilot;
pub mod cursor;
pub mod gemini;
pub mod opencode;
pub mod windsurf;
use crate::Agent;

use duxit_core::baseline::BASELINE_FILE;
use duxit_core::engine::{EXTENSIONS, Project, find_root, minified};
use duxit_core::index::Snapshot;
use duxit_core::policy::Phase;
use duxit_core::{CONFIG_FILE, Error, RULES_DIR, report};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The command every hook entry runs, after the path to `duxit`.
pub const HOOK_COMMAND: &str = "duxit hook claude";

/// npm, pnpm and yarn workspaces may hoist the bin to a folder above.
fn local_bin_depth(root: &Path) -> Option<usize> {
    root.ancestors()
        .position(|dir| dir.join("node_modules/.bin/duxit").is_file())
}

/// The hook command for the project at `root`: npm's local `duxit` when it
/// is installed there (hooks do not see `node_modules/.bin` on PATH), else
/// `duxit` from PATH.
pub fn hook_command(root: &Path) -> String {
    if let Some(up) = local_bin_depth(root) {
        let prefix = "../".repeat(up);
        return format!("\"$CLAUDE_PROJECT_DIR\"/{prefix}node_modules/.bin/{HOOK_COMMAND}");
    }
    HOOK_COMMAND.to_string()
}

const FILE_TOOLS: &str = "Edit|Write|MultiEdit|NotebookEdit";

/// Read one client event and return its JSON response, if any.
pub fn hook(agent: Agent) -> Result<Option<Value>, Error> {
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|e| Error::new(format!("hook input: {e}")))?;
    let input: Value =
        serde_json::from_str(&input).map_err(|e| Error::new(format!("hook input: {e}")))?;
    if agent == Agent::OpenCode {
        return opencode::hook(&input).map(Some);
    }
    if agent == Agent::Cline {
        return cline::hook(&input).map(Some);
    }
    if agent == Agent::Windsurf {
        return windsurf::hook(&input);
    }
    if agent == Agent::Antigravity {
        return antigravity::hook(&input);
    }
    let event = input["hook_event_name"].as_str().unwrap_or_default();
    let mut result = handle(agent, event, &input)?;
    if agent == Agent::Copilot
        && let Some(reply) = result.as_mut()
    {
        copilot::format_response(event, reply);
    }
    // Cursor permission hooks expect a valid permission response even on success.
    if agent == Agent::Cursor && result.is_none() {
        return Ok(Some(match event {
            "preToolUse" | "beforeShellExecution" => json!({"permission":"allow"}),
            _ => json!({}),
        }));
    }
    Ok(result)
}

fn handle(agent: Agent, event: &str, input: &Value) -> Result<Option<Value>, Error> {
    let cwd = input["cwd"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_default();
    let tool = input["tool_name"].as_str().unwrap_or_default();
    let command = if agent == Agent::Cursor {
        &input["command"]
    } else {
        &input["tool_input"]["command"]
    }
    .as_str()
    .unwrap_or_default();
    let paths: Vec<PathBuf> = match agent {
        Agent::Claude => input["tool_input"]["file_path"]
            .as_str()
            .or(input["tool_input"]["notebook_path"].as_str())
            .map(|f| lexical(&cwd.join(f)))
            .into_iter()
            .collect(),
        Agent::Copilot => copilot::paths(&cwd, tool, &input["tool_input"]),
        Agent::Codex if tool == "apply_patch" => codex::paths(&cwd, command),
        Agent::Codex | Agent::Cline | Agent::OpenCode => Vec::new(),
        Agent::Cursor if matches!(tool, "Write" | "Delete" | "StrReplace" | "Edit") => {
            let args = &input["tool_input"];
            ["path", "file_path", "target_file", "filePath"]
                .into_iter()
                .filter_map(|key| args[key].as_str())
                .map(|path| lexical(&cwd.join(path)))
                .collect()
        }
        Agent::Cursor => Vec::new(),
        Agent::Gemini | Agent::Antigravity | Agent::Windsurf => input["tool_input"]["file_path"]
            .as_str()
            .map(|f| lexical(&cwd.join(f)))
            .into_iter()
            .collect(),
    };
    let is_shell = match agent {
        Agent::Cline | Agent::OpenCode => false,
        Agent::Copilot => matches!(
            tool,
            "bash" | "Bash" | "powershell" | "PowerShell" | "run_in_terminal"
        ),
        Agent::Cursor => event == "beforeShellExecution",
        Agent::Antigravity | Agent::Windsurf => tool == "run_command",
        Agent::Gemini => tool == "run_shell_command",
        Agent::Claude | Agent::Codex => tool == "Bash",
    };
    let deny_response = |reason: &str| {
        if agent == Agent::Cursor {
            json!({"permission":"deny","agent_message":reason,"user_message":reason})
        } else if matches!(agent, Agent::Gemini | Agent::Antigravity | Agent::Windsurf) {
            json!({"decision": "deny", "reason": reason})
        } else {
            deny(reason)
        }
    };
    match (agent, event) {
        (Agent::Claude | Agent::Codex | Agent::Copilot, "PreToolUse")
        | (Agent::Gemini | Agent::Antigravity | Agent::Windsurf, "BeforeTool")
        | (Agent::Cursor, "beforeShellExecution")
            if is_shell =>
        {
            Ok(shell_denial(&cwd, command)?.as_deref().map(deny_response))
        }
        (Agent::Claude | Agent::Codex | Agent::Copilot, "PreToolUse")
        | (Agent::Gemini | Agent::Antigravity | Agent::Windsurf, "BeforeTool")
        | (Agent::Cursor, "preToolUse") => {
            Ok(write_denial(&cwd, &paths).as_deref().map(deny_response))
        }
        (Agent::Claude | Agent::Codex | Agent::Copilot, "PostToolUse")
        | (Agent::Gemini, "AfterTool")
        | (Agent::Cursor, "postToolUse") => edit_advice(agent, &cwd, paths),
        (Agent::Claude | Agent::Codex | Agent::Copilot, "Stop")
        | (Agent::Gemini, "AfterAgent")
        | (Agent::Cursor, "stop") => {
            if agent == Agent::Cursor
                && (input["status"] != "completed" || input["loop_count"].as_u64().unwrap_or(0) > 0)
            {
                return Ok(None);
            }
            let Some((report, blocking)) = check_changed(&cwd, Phase::Done)? else {
                return Ok(None);
            };
            if blocking == 0 {
                return Ok(None);
            }
            if agent == Agent::Cursor {
                return Ok(Some(
                    json!({"followup_message": format!("duxit: not done yet.\n{report}{FIX_HINT}")}),
                ));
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
            let decision = if agent == Agent::Gemini {
                "deny"
            } else {
                "block"
            };
            Ok((blocking > 0).then(|| {
                json!({"decision": decision, "reason": format!("duxit: not done yet.\n{report}{FIX_HINT}")})
            }))
        }
        _ => Ok(None),
    }
}

fn shell_denial(cwd: &Path, command: &str) -> Result<Option<String>, Error> {
    if let Some(reason) = blocked_command(command) {
        return Ok(Some(reason));
    }
    if !runs(command, &["git"], "push") {
        return Ok(None);
    }
    let Some((report, blocking)) = check_outgoing(cwd)? else {
        return Ok(None);
    };
    Ok((blocking > 0).then(|| format!("duxit: do not push yet.\n{report}{FIX_HINT}")))
}

fn write_denial(cwd: &Path, paths: &[PathBuf]) -> Option<String> {
    // Both forms: a symlinked `.duxit/rules` resolves to a path that
    // is not protected, and a link to it from elsewhere to one that is.
    // Outside a project too: `~/.claude/settings.json` can turn the
    // hooks off.
    // Windows and macOS ignore case: `DUXIT.JSON` is `duxit.json`.
    let is = |p: &Path| {
        let p = p.to_string_lossy().replace('\\', "/");
        protected(&if cfg!(any(windows, target_os = "macos")) {
            p.to_lowercase()
        } else {
            p
        })
    };
    let given = paths.iter().find(|p| is(p) || is(&canonical(p)))?;
    let rel = given.strip_prefix(cwd).unwrap_or(given).display();
    Some(format!(
        "duxit: agents may not edit {rel}. To change a rule, run `duxit propose <file>`; a person accepts it with `duxit accept <id>`. Ask the person for changes to {CONFIG_FILE}, the baseline or agent settings."
    ))
}

// A single Codex patch can change several files, including files in
// different Duxit projects. Load each project once and cap its own report.
fn edit_advice(agent: Agent, cwd: &Path, paths: Vec<PathBuf>) -> Result<Option<Value>, Error> {
    let Some(additional) = edit_message(cwd, paths)? else {
        return Ok(None);
    };
    if agent == Agent::Cursor {
        return Ok(Some(json!({"additional_context":additional})));
    }
    let specific = if agent == Agent::Gemini {
        json!({"additionalContext": additional})
    } else {
        json!({
            "hookEventName": "PostToolUse",
            "additionalContext": additional,
        })
    };
    Ok(Some(json!({"hookSpecificOutput": specific})))
}

fn edit_message(cwd: &Path, paths: Vec<PathBuf>) -> Result<Option<String>, Error> {
    let mut groups = std::collections::BTreeMap::<PathBuf, Vec<PathBuf>>::new();
    for path in paths {
        let file = canonical(&path);
        if file.is_file()
            && let Some(root) = project_root(&file)
        {
            groups.entry(root).or_default().push(file);
        }
    }
    let mut text = String::new();
    let mut review = String::new();
    for (root, paths) in groups {
        let mut project = load(&root)?;
        project.load_baseline()?;
        let files = project.files(&paths, &root)?;
        if files.is_empty() {
            continue;
        }

        let rels: Vec<_> = files.iter().map(|file| project.rel(file)).collect();
        review.push_str(&duxit_core::review::guidance(&project, &rels));
        let files: Vec<_> = files
            .into_iter()
            .filter(|file| {
                file.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| EXTENSIONS.contains(&e))
            })
            .collect();
        if files.is_empty() {
            continue;
        }
        let outcome = project.check_files(&files, Some(Phase::Edit))?;
        if !outcome.problems.is_empty() {
            let show = crate::paths::shower(&project.root, cwd, true);
            text.push_str(&report::text_with(
                &outcome,
                &report::rule_info(&project),
                project.config.cap as usize,
                &show,
            ));
        }
    }
    if text.is_empty() && review.is_empty() {
        return Ok(None);
    }
    Ok(Some(format!(
        "duxit (advice, nothing blocks yet):\n{text}\n{review}"
    )))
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

/// `path` with `.` and `..` resolved by hand; links are kept.
pub(crate) fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            c => out.push(c),
        }
    }
    out
}

/// `path` with links resolved (macOS `/var` is `/private/var`), also when
/// the file does not exist yet: the nearest folder that exists is resolved.
fn canonical(path: &Path) -> PathBuf {
    path.ancestors()
        .find_map(|a| {
            let rest = path.strip_prefix(a).ok()?;
            let mut out = dunce::canonicalize(a).ok()?;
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
/// is not in a duxit project or not in git.
fn check_changed(cwd: &Path, phase: Phase) -> Result<Option<(String, usize)>, Error> {
    let Ok(root) = find_root(cwd) else {
        return Ok(None);
    };
    // Without git nothing tells what changed. Advice on edits still works.
    if git_top(&root).is_none() {
        return Ok(None);
    }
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

/// Check the committed version of each file that `git push` sends. `None`
/// when `cwd` is not in a duxit project or nothing is outgoing.
fn check_outgoing(cwd: &Path) -> Result<Option<(String, usize)>, Error> {
    let Some(top) = git_top(cwd) else {
        return Ok(None);
    };
    let head = git_text(&top, &["rev-parse", "--verify", "HEAD"])
        .ok_or_else(|| Error::new("cannot resolve the commit to push"))?;
    let tree = Commit::new(top, head)?;
    let cwd = dunce::canonicalize(cwd).map_err(|e| Error::new(e.to_string()))?;
    let Some(root) = tree.project_root(&cwd)? else {
        return Ok(None);
    };
    let base = comparison_base(root, &tree.head)?;
    let names = git(
        root,
        &[
            "diff",
            "-z",
            "--name-only",
            "--no-renames",
            "--diff-filter=d",
            &base,
            &tree.head,
        ],
    )
    .ok_or_else(|| Error::new("cannot list outgoing changes"))?;
    let paths: Vec<_> = under(&tree.top, root, &names)
        .into_iter()
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| EXTENSIONS.contains(&e))
        })
        .collect();
    if paths.is_empty() {
        return Ok(None);
    }
    let mut files = Vec::new();
    for path in paths {
        if tree.paths.contains(&path) {
            let bytes = tree.read(&path)?;
            files.push((path, bytes));
        }
    }
    let project = Project::load_snapshot(root, Box::new(tree))?;
    for note in &project.notes {
        eprintln!("duxit: note: {note}");
    }
    files.retain(|(p, _)| !project.ignore.is_match(project.rel(p)));
    let outcome = project.check_contents(&files, Some(Phase::Push))?;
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
        || parts.ends_with(&[".codex", "hooks.json"])
        || parts.ends_with(&[".codex", "config.toml"])
        || parts.windows(3).any(|p| p[0]==".github" && p[1]=="hooks" && p[2].ends_with(".json"))
        || parts.ends_with(&[".agents", "hooks.json"])
        || parts.windows(2).any(|p| matches!(p[0], ".clinerules" | ".cline") && p[1]=="hooks")
        || parts.windows(2).any(|p| p[0]==".opencode" && matches!(p[1],"plugins"|"plugin"))
        || parts.ends_with(&[".windsurf", "hooks.json"])
        || parts.ends_with(&[".devin", "hooks.json"])
        || parts.ends_with(&[".cursor", "hooks.json"])
        || parts.ends_with(&[".gemini", "settings.json"])
        || parts.ends_with(&[".claude", "settings.json"])
        || parts.ends_with(&[".claude", "settings.local.json"])
        || parts.ends_with(&[".duxit", "baseline.json"])
        // A proposal is changed only through `duxit propose`, so what a
        // person reviewed is what `duxit accept` installs.
        || parts
            .windows(3)
            .any(|w| w[0] == ".duxit" && matches!(w[1],"rules"|"proposals"|"review"))
}

/// Does a shell command run one of `programs` with the subcommand `sub`? Also
/// with options between them (`git -C app push`), a path or an npm version
/// (`npx duxit@latest accept`).
// shortcut: a word match, not a shell parser, see `blocked_command`. An option
// value with a space in it hides the subcommand.
fn runs(command: &str, programs: &[&str], sub: &str) -> bool {
    let words: Vec<&str> = command
        .split(|c: char| c.is_whitespace() || ";&|()`\"'".contains(c))
        .filter(|w| !w.is_empty())
        .collect();
    let is_program = |word: &str| {
        let word = word
            .rfind('@')
            .filter(|at| *at > 0)
            .map_or(word, |at| &word[..at])
            .trim_end_matches(".exe")
            .trim_end_matches(".cmd");
        programs.contains(&word) || word.rsplit(['/', '\\']).next() == Some(programs[0])
    };
    words.iter().enumerate().any(|(i, word)| {
        let mut rest = words[i + 1..].iter();
        is_program(word)
            && loop {
                match rest.next() {
                    Some(&("-C" | "-c" | "--git-dir" | "--work-tree")) => {
                        rest.next();
                    }
                    // `\\` continues the line.
                    Some(w) if w.starts_with('-') || *w == "\\" => {}
                    w => break w == Some(&sub),
                }
            }
    })
}

/// Why a shell command is refused, if it is.
// shortcut: a text match, not a shell parser; it stops an agent that follows
// the rules by mistake, not one that hides a write. Upgrade with a real
// parser if agents get around it.
pub fn blocked_command(command: &str) -> Option<String> {
    for sub in ["accept", "baseline", "init"] {
        if runs(command, &["duxit", "@duxit/cli"], sub) {
            return Some(format!(
                "duxit: `duxit {sub}` is for a person, not an agent. Ask the person to run it."
            ));
        }
    }
    let names = [
        CONFIG_FILE,
        BASELINE_FILE,
        RULES_DIR,
        ".duxit/proposals",
        ".duxit/review",
        ".claude/settings",
        ".codex/hooks.json",
        ".codex/config.toml",
        ".gemini/settings.json",
        ".cursor/hooks.json",
        ".windsurf/hooks.json",
        ".opencode/plugin",
        ".clinerules/hooks",
        ".cline/hooks",
        ".devin/hooks.json",
        ".agents/hooks.json",
        ".github/hooks/",
    ];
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
            "duxit: this command may change {CONFIG_FILE}, {RULES_DIR}/, .duxit/review/, {BASELINE_FILE}, \
             .claude/settings*.json, .codex/hooks.json, .codex/config.toml, .gemini/settings.json, .cursor/hooks.json, .agents/hooks.json, .windsurf/hooks.json, .devin/hooks.json, .clinerules/hooks/, .cline/hooks/, .opencode/plugins/ or .github/hooks/, \
             which agents may not edit. Read them with the Read tool. To change a rule, run \
             `duxit propose <file>`."
        ));
    }
    None
}

/// Files changed against the upstream branch (or `HEAD`): commits not
/// pushed yet, staged and unstaged changes, and untracked files. Only files
/// duxit checks, under `root`.
pub fn changed_files(root: &Path) -> Result<Vec<PathBuf>, Error> {
    let root = dunce::canonicalize(root).map_err(|e| Error::new(e.to_string()))?;
    Ok(changed_paths(&root)?
        .into_iter()
        .filter(|p| {
            // A symlink to a file outside the project is not ours to check.
            dunce::canonicalize(p).is_ok_and(|c| c.starts_with(&root))
                && p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| EXTENSIONS.contains(&e))
                // `duxit baseline` does not record them.
                && !minified(p)
        })
        .collect())
}

/// Protected files (see `protected`) this branch changes or deletes,
/// relative to `root`. Empty outside git.
pub fn protected_changes(root: &Path) -> Result<Vec<String>, Error> {
    let root = dunce::canonicalize(root).map_err(|e| Error::new(e.to_string()))?;
    // Outside git there is no branch, so nothing to list.
    if git_text(&root, &["rev-parse", "--show-toplevel"]).is_none() {
        return Ok(Vec::new());
    }
    Ok(changed_paths(&root)?
        .iter()
        .filter_map(|p| p.strip_prefix(&root).ok())
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .filter(|rel| protected(rel))
        .collect())
}

fn git(dir: &Path, args: &[&str]) -> Option<Vec<u8>> {
    duxit_core::git_command(dir)
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| o.stdout)
}

fn git_text(dir: &Path, args: &[&str]) -> Option<String> {
    git(dir, args).map(|b| String::from_utf8_lossy(&b).trim_end().to_string())
}

fn git_top(root: &Path) -> Option<PathBuf> {
    let top = PathBuf::from(git_text(root, &["rev-parse", "--show-toplevel"])?);
    Some(dunce::canonicalize(&top).unwrap_or(top))
}

/// Compare against the PR base, upstream or default branch.
fn comparison_base(root: &Path, head: &str) -> Result<String, Error> {
    // In a GitHub pull request, compare with the branch it targets, not a
    // guess: a PR into `release` must not count `main`'s files as changed.
    let pr_base = std::env::var("GITHUB_BASE_REF")
        .ok()
        .filter(|b| !b.is_empty());
    let base = match &pr_base {
        Some(b) => git_text(
            root,
            &["merge-base", head, &format!("refs/remotes/origin/{b}")],
        ),
        None => [
            "@{upstream}",
            "origin/HEAD",
            "origin/main",
            "origin/master",
            "main",
            "master",
        ]
        .iter()
        .find_map(|b| git_text(root, &["merge-base", head, b])),
    };
    let base = match base {
        Some(b) => b,
        // A shallow CI checkout (the actions/checkout default) has no base:
        // comparing with HEAD would quietly check nothing.
        None if git_text(root, &["rev-parse", "--is-shallow-repository"]).as_deref()
            == Some("true") =>
        {
            return Err(Error::new(
                "this clone is shallow and has no branch to compare with, so duxit cannot tell what changed; check out the full history (actions/checkout: `fetch-depth: 0`)",
            ));
        }
        None if let Some(b) = pr_base => {
            return Err(Error::new(format!(
                "cannot find the pull request's base branch `origin/{b}` (GITHUB_BASE_REF), so duxit cannot tell what changed; fetch it (actions/checkout: `fetch-depth: 0`)"
            )));
        }
        // A new repository, or one without a main branch: only uncommitted work.
        None => head.into(),
    };
    Ok(base)
}

// Git's -z output contains native filename bytes, including tabs and newlines.
fn git_path(name: &[u8]) -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        PathBuf::from(std::ffi::OsStr::from_bytes(name))
    }
    #[cfg(not(unix))]
    PathBuf::from(String::from_utf8_lossy(name).as_ref())
}

/// `-z` names from git, as paths under `root`.
fn under(top: &Path, root: &Path, names: &[u8]) -> Vec<PathBuf> {
    names
        .split(|b| *b == 0)
        .filter(|n| !n.is_empty())
        .map(|n| top.join(git_path(n)))
        .filter(|p| p.starts_with(root))
        .collect()
}

/// Every changed path under `root`, deleted files included. Renames count
/// as a delete and an add, so a rule moved away is still listed.
fn changed_paths(root: &Path) -> Result<Vec<PathBuf>, Error> {
    let top = git_top(root).ok_or_else(|| Error::new("--changed needs a git repository"))?;
    let base = comparison_base(root, "HEAD")?;
    let mut names = Vec::new();
    for args in [
        &["diff", "-z", "--name-only", "--no-renames", base.as_str()][..],
        // A repository with no commit yet has no HEAD: staged files.
        &["diff", "-z", "--name-only", "--no-renames", "--cached"],
        &[
            "ls-files",
            "-z",
            "--others",
            "--exclude-standard",
            "--full-name",
        ],
    ] {
        match git(root, args) {
            Some(found) => names.extend(found),
            // A failure must not look like "nothing changed".
            None if git_text(root, &["rev-parse", "--verify", "HEAD"]).is_some() => {
                return Err(Error::new(format!("`git {}` failed", args.join(" "))));
            }
            None => {}
        }
        names.push(0);
    }
    let root = dunce::canonicalize(root).map_err(|e| Error::new(e.to_string()))?;
    let mut out = under(&top, &root, &names);
    out.sort();
    out.dedup();
    Ok(out)
}

/// List the whole repository so imports can reach sibling packages. Read only the blobs needed by outgoing
/// files and their checks. Never follow a symlink into the working tree.
#[derive(Debug)]
struct Commit {
    top: PathBuf,
    head: String,
    paths: BTreeSet<PathBuf>,
    links: BTreeSet<PathBuf>,
}

impl Commit {
    fn new(top: PathBuf, head: String) -> Result<Self, Error> {
        let listing = git(&top, &["ls-tree", "-rz", &head])
            .ok_or_else(|| Error::new("cannot list files in the outgoing commit"))?;
        let mut paths = BTreeSet::new();
        let mut links = BTreeSet::new();
        for entry in listing.split(|b| *b == 0).filter(|e| !e.is_empty()) {
            let name = entry
                .splitn(2, |b| *b == b'\t')
                .nth(1)
                .ok_or_else(|| Error::new("cannot read file name in the outgoing commit"))?;
            let path = top.join(git_path(name));
            if entry.starts_with(b"100") {
                paths.insert(path);
            } else {
                links.insert(path);
            }
        }
        Ok(Self {
            top,
            head,
            paths,
            links,
        })
    }

    // Local deletions and untracked nested configs must not redirect a push.
    fn project_root<'a>(&self, cwd: &'a Path) -> Result<Option<&'a Path>, Error> {
        for root in cwd.ancestors().take_while(|d| d.starts_with(&self.top)) {
            let config = root.join(CONFIG_FILE);
            if self.links.contains(&config) {
                return Err(Error::new(format!(
                    "{} must be a regular committed file",
                    config.display()
                )));
            }
            if self.paths.contains(&config) {
                let rules = root.join(RULES_DIR);
                if let Some(path) = self.links.iter().find(|p| {
                    **p == root.join(".duxit")
                        || **p == rules
                        || **p == root.join(BASELINE_FILE)
                        || (p.parent() == Some(&rules) && p.extension().is_some_and(|e| e == "md"))
                }) {
                    return Err(Error::new(format!(
                        "cannot load committed policy through a link or submodule: {}",
                        path.display()
                    )));
                }
                return Ok(Some(root));
            }
        }
        if find_root(cwd).is_ok() {
            return Err(Error::new("no committed duxit.json for this push"));
        }
        Ok(None)
    }
}

impl Snapshot for Commit {
    fn paths(&self) -> &BTreeSet<PathBuf> {
        &self.paths
    }

    fn read(&self, path: &Path) -> Result<Vec<u8>, Error> {
        let name = path
            .strip_prefix(&self.top)
            .map_err(|_| Error::new("file outside repository"))?;
        let mut object = std::ffi::OsString::from(format!("{}:", self.head));
        #[cfg(windows)]
        object.push(name.to_string_lossy().replace('\\', "/"));
        #[cfg(not(windows))]
        object.push(name);
        duxit_core::git_command(&self.top)
            .args(["cat-file", "blob"])
            .arg(object)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| o.stdout)
            .ok_or_else(|| Error::new(format!("cannot read committed file {}", name.display())))
    }
}

pub struct McpSetup {
    original: Option<String>,
    settings: Value,
    pub needs_path: bool,
}

fn read_settings(path: &Path) -> Result<Option<String>, Error> {
    let error = |e| Error::new(format!("{}: {e}", path.display()));
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => std::fs::read_to_string(path)
            .map(|t| Some(duxit_core::no_bom(&t).to_owned()))
            .map_err(error),
        Ok(_) => Err(Error::new(format!(
            "{} must be a regular file",
            path.display()
        ))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(error(e)),
    }
}

/// Validate the shared config before creating a project or installing hooks.
/// Leave an existing server alone, including custom arguments and credentials.
pub fn prepare_mcp(root: &Path) -> Result<Option<McpSetup>, Error> {
    let original = read_settings(&root.join(".mcp.json"))?;
    let mut settings: Value = serde_json::from_str(original.as_deref().unwrap_or("{}"))
        .map_err(|e| Error::new(format!(".mcp.json: {e}")))?;
    let servers = settings
        .as_object_mut()
        .ok_or_else(|| Error::new(".mcp.json must be an object"))?
        .entry("mcpServers")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| Error::new(".mcp.json: mcpServers must be an object"))?;
    if let Some(existing) = servers.get("duxit") {
        if !existing.is_object() {
            return Err(Error::new(".mcp.json: mcpServers.duxit must be an object"));
        }
        return Ok(None);
    }
    // Resolve local and hoisted bins without downloading packages at startup.
    let needs_path = local_bin_depth(root).is_none();
    let server = if needs_path {
        json!({"command":"duxit", "args":["mcp"]})
    } else if cfg!(windows) {
        json!({"command":"cmd.exe", "args":["/d", "/c", "npx", "--offline", "--no-install", "duxit", "mcp"]})
    } else {
        json!({"command":"npx", "args":["--offline", "--no-install", "duxit", "mcp"]})
    };
    servers.insert("duxit".into(), server);
    Ok(Some(McpSetup {
        original,
        settings,
        needs_path,
    }))
}

pub fn install_mcp(root: &Path, setup: &McpSetup) -> Result<(), Error> {
    save_settings(
        &root.join(".mcp.json"),
        &setup.settings,
        &setup.original,
        "--mcp",
    )
}

struct SettingsLock(PathBuf);

impl SettingsLock {
    fn acquire(path: &Path, flag: &str) -> Result<Self, Error> {
        let name = path
            .file_name()
            .map(|n| format!("{}.lock", n.to_string_lossy()))
            .unwrap_or_else(|| "settings.lock".to_string());
        let lock_path = path
            .parent()
            .expect("project settings have a parent directory")
            .join(name);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock_path)
        {
            Ok(_) => Ok(Self(lock_path)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(Error::new(format!(
                "{} is already being updated ({}). Retry duxit init {flag}.",
                path.display(),
                lock_path.display()
            ))),
            Err(e) => Err(Error::new(format!("{}: {e}", path.display()))),
        }
    }
}

impl Drop for SettingsLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Atomically replace `path` if its contents still match `original`.
/// Cooperating `duxit init` writers are serialized with a sibling `.lock` file;
/// external editors writing between the final read and rename cannot be
/// prevented without OS-level compare-and-swap.
fn save_settings(
    path: &Path,
    settings: &Value,
    original: &Option<String>,
    flag: &str,
) -> Result<(), Error> {
    let text = serde_json::to_string_pretty(settings).expect("serializes");
    save_file(path, &text, original, flag, false)
}

fn save_file(
    path: &Path,
    text: &str,
    original: &Option<String>,
    flag: &str,
    executable: bool,
) -> Result<(), Error> {
    use std::io::Write;
    let _lock = SettingsLock::acquire(path, flag)?;
    let root = path
        .parent()
        .expect("project settings have a parent directory");
    let error = |e| Error::new(format!("{}: {e}", path.display()));
    let mut temp = tempfile::NamedTempFile::new_in(root).map_err(error)?;
    writeln!(temp, "{text}").map_err(error)?;
    if executable {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            temp.as_file()
                .set_permissions(std::fs::Permissions::from_mode(0o755))
                .map_err(error)?;
        }
    }
    let retry = || {
        Error::new(format!(
            "{} changed during setup. Retry duxit init {flag}.",
            path.display()
        ))
    };
    if let Some(original) = original {
        if read_settings(path)?.as_ref() != Some(original) {
            return Err(retry());
        }
        temp.persist(path).map_err(|e| error(e.error))?;
    } else {
        temp.persist_noclobber(path).map_err(|e| {
            if e.error.kind() == std::io::ErrorKind::AlreadyExists {
                retry()
            } else {
                error(e.error)
            }
        })?;
    }
    Ok(())
}

/// Add duxit's hooks to `.claude/settings.json` under `root`, keeping what
/// is there. Returns false when they were there already.
pub fn prepare_claude_hooks(root: &Path) -> Result<Option<Value>, Error> {
    let path = root.join(".claude/settings.json");
    let mut settings: Value = match std::fs::read_to_string(&path) {
        Ok(t) => serde_json::from_str(duxit_core::no_bom(&t))
            .map_err(|e| Error::new(format!("{}: {e}", path.display())))?,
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
        let ours = list.iter_mut().find(|e| {
            e["hooks"].as_array().is_some_and(|h| {
                h.iter().any(|h| {
                    h["command"]
                        .as_str()
                        .is_some_and(|c| c.ends_with(HOOK_COMMAND))
                })
            })
        });
        if let Some(entry) = ours {
            // duxit installed or removed with npm since the last init: point
            // at the duxit that is there now.
            let want = hook_command(root);
            for h in entry["hooks"].as_array_mut().into_iter().flatten() {
                let ours = h["command"]
                    .as_str()
                    .is_some_and(|c| c.ends_with(HOOK_COMMAND));
                if ours && h["command"] != want {
                    h["command"] = json!(want);
                    added = true;
                }
            }
            // A narrower matcher (say only `Edit`) would leave `Write` and
            // `Bash` unchecked: widen it to ours.
            let covers = |m: &str| {
                let have: Vec<&str> = entry["matcher"].as_str().unwrap_or("").split('|').collect();
                m.split('|').all(|t| have.contains(&t))
            };
            let no_matcher = matches!(entry["matcher"].as_str(), None | Some("") | Some("*"));
            if let Some(m) = matcher.filter(|m| !no_matcher && !covers(m)) {
                entry["matcher"] = json!(m);
                added = true;
            }
            continue;
        }
        let mut entry = json!({"hooks": [{"type": "command", "command": hook_command(root)}]});
        if let Some(m) = matcher {
            entry["matcher"] = json!(m);
        }
        list.push(entry);
        added = true;
    }
    Ok(added.then_some(settings))
}

pub fn install_claude_hooks(root: &Path, settings: &Value) -> Result<(), Error> {
    let path = root.join(".claude/settings.json");
    let error = |e| Error::new(format!("{}: {e}", path.display()));
    std::fs::create_dir_all(root.join(".claude")).map_err(error)?;
    let text = serde_json::to_string_pretty(settings).expect("serializes") + "\n";
    std::fs::write(&path, text).map_err(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_setup_preserves_intervening_creations_and_edits() {
        for original in [None, Some(r#"{"mcpServers":{}}"#)] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join(".mcp.json");
            if let Some(text) = original {
                std::fs::write(&path, text).unwrap();
            }
            let setup = prepare_mcp(dir.path()).unwrap().unwrap();
            let edit = r#"{"mcpServers":{"other":{"command":"custom"}}}"#;
            std::fs::write(&path, edit).unwrap();
            let err = install_mcp(dir.path(), &setup).unwrap_err();
            assert!(err.0.contains("Retry duxit init --mcp"));
            assert_eq!(std::fs::read_to_string(path).unwrap(), edit);
        }
    }

    #[test]
    fn protected_paths_and_commands() {
        assert!(protected("duxit.json"));
        assert!(protected(".duxit/rules/a.md"));
        assert!(protected(".duxit/review/model.md"));
        assert!(protected(".duxit/baseline.json"));
        assert!(protected(".duxit/proposals/a.md"));
        assert!(!protected("src/duxit.json.ts"));
        assert!(protected("src/duxit.json"));
        assert!(protected("web/.duxit/rules/a.md"));
        assert!(protected("web/.duxit/baseline.json"));
        assert!(!protected("docs/.duxit/rules"));
        assert!(protected(".claude/settings.json"));
        assert!(protected(".claude/settings.local.json"));
        assert!(protected(".codex/hooks.json"));
        assert!(protected(".codex/config.toml"));
        assert!(protected(".gemini/settings.json"));
        assert!(!protected(".claude/commands/a.md"));
        assert!(blocked_command("echo '{}' > .claude/settings.local.json").is_some());
        assert!(blocked_command("echo 'hooks = false' > .codex/config.toml").is_some());
        assert!(blocked_command("echo '{}' > .gemini/settings.json").is_some());
        for bad in [
            "duxit accept x",
            "~/duxit/target/release/duxit baseline",
            "echo '{}' > duxit.json",
            "sed -i 's/error/off/' .duxit/rules/a.md",
            "rm .duxit/baseline.json",
            "npx @duxit/cli accept x",
            "npx duxit@latest  baseline",
            "npm exec @duxit/cli@next -- init --mcp",
        ] {
            assert!(blocked_command(bad).is_some(), "{bad}");
        }
        for ok in [
            "cat duxit.json 2>&1",
            "duxit check --phase done",
            "duxit propose /tmp/rule.md",
            "duxit explain duxit/no-px",
            "npm test > out.txt",
            "npx @duxit/cli check src/init",
        ] {
            assert!(blocked_command(ok).is_none(), "{ok}");
        }
        for push in [
            "git push",
            "git  push origin x",
            "cd a && /usr/bin/git -C ../b -c a.b=c --no-pager push",
            "bash -c \"git push\"",
            "git \\\n push",
        ] {
            assert!(runs(push, &["git"], "push"), "{push}");
        }
        for other in ["git stash push", "git -C push status", "git log push"] {
            assert!(!runs(other, &["git"], "push"), "{other}");
        }
    }
}
