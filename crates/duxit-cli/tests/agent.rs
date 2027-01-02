//! Phase 4 acceptance (PLAN.md §6): in a demo repo an agent edits a file,
//! gets advice within the hook, cannot finish while a strict problem
//! remains, and can propose (not apply) a rule change.

use serde_json::{Value, json};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const RULE: &str = include_str!(
    "../../../tests/corpus/node_modules/@opticaal/duxit-rules/rules/no-native-checkbox.md"
);

fn duxit(cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_duxit"))
        .env_remove("GITHUB_BASE_REF")
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// Run `duxit hook claude` with `input` (plus `cwd`) on stdin. Returns the
/// exit code and the JSON answer (Null when there is none).
fn hook(root: &Path, input: Value) -> (i32, Value) {
    agent_hook(root, "claude", input)
}

fn agent_hook(root: &Path, agent: &str, mut input: Value) -> (i32, Value) {
    input["cwd"] = json!(root.to_str().unwrap());
    let out = raw_hook(root, agent, input);
    let answer = if out.stdout.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(&out.stdout)))
    };
    (out.status.code().unwrap(), answer)
}

fn raw_hook(root: &Path, agent: &str, input: Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_duxit"))
        .env_remove("GITHUB_BASE_REF")
        .args(["hook", agent])
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn git(root: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(root)
        .output()
        .unwrap()
        .status
        .success();
    assert!(ok, "git {args:?}");
}

fn write(root: &Path, rel: &str, body: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, body).unwrap();
}

/// A strict project in git, with one committed file that already has a
/// problem (so `--changed` must leave it out).
fn demo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q"]);
    write(root, "duxit.json", "{\"mode\": \"strict\"}\n");
    write(root, ".duxit/rules/no-native-checkbox.md", RULE);
    write(root, "old.html", "<input type=\"checkbox\">\n");
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "start"]);
    dir
}

fn edit_event(event: &str, root: &Path, rel: &str) -> Value {
    json!({
        "hook_event_name": event,
        "tool_name": "Edit",
        "tool_input": {"file_path": root.join(rel).to_str().unwrap()},
    })
}

#[test]
fn init_adds_the_hooks_once_and_keeps_other_settings() {
    let dir = demo();
    let root = dir.path();
    write(root, ".claude/settings.json", "{\"model\": \"x\"}");
    let out = duxit(root, &["init", "--agent", "claude"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(!root.join(".mcp.json").exists());
    let before = std::fs::read_to_string(root.join(".claude/settings.json")).unwrap();
    let v: Value = serde_json::from_str(&before).unwrap();
    assert_eq!(v["model"], "x");
    for event in ["PreToolUse", "PostToolUse", "Stop"] {
        assert_eq!(
            v["hooks"][event][0]["hooks"][0]["command"],
            "duxit hook claude"
        );
    }
    assert_eq!(
        v["hooks"]["PreToolUse"][0]["matcher"],
        "Edit|Write|MultiEdit|NotebookEdit|Bash"
    );
    duxit(root, &["init", "--agent", "claude"]);
    let after = std::fs::read_to_string(root.join(".claude/settings.json")).unwrap();
    assert_eq!(before, after);
}

#[test]
fn an_agent_gets_advice_cannot_stop_and_can_only_propose() {
    let dir = demo();
    let root = dir.path();

    // 1. The agent edits a file: advice, never a block.
    write(root, "src/new.html", "<input type=\"checkbox\">\n");
    let (code, v) = hook(root, edit_event("PostToolUse", root, "src/new.html"));
    assert_eq!(code, 0);
    let advice = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(advice.contains("opticaal/no-native-checkbox"), "{advice}");
    assert!(advice.contains("src/new.html"), "{advice}");

    // 2. It tries to finish: blocked, with only the changed file reported.
    let (code, v) = hook(
        root,
        json!({"hook_event_name": "Stop", "stop_hook_active": false}),
    );
    assert_eq!(code, 0);
    assert_eq!(v["decision"], "block");
    let reason = v["reason"].as_str().unwrap();
    assert!(
        reason.contains("src/new.html") && !reason.contains("old.html"),
        "{reason}"
    );

    // Committed on a new branch, a push is refused too.
    git(root, &["checkout", "-q", "-b", "feature"]);
    git(root, &["add", "src/new.html"]);
    git(root, &["commit", "-q", "-m", "settings"]);
    let push = json!({"hook_event_name": "PreToolUse", "tool_name": "Bash",
                      "tool_input": {"command": "git push origin HEAD"}});
    let (_, v) = hook(root, push.clone());
    assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny");

    // 3. It may not weaken the rule, in a file tool or in the shell.
    let (_, v) = hook(
        root,
        edit_event("PreToolUse", root, ".duxit/rules/no-native-checkbox.md"),
    );
    assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny");
    let (_, v) = hook(root, edit_event("PreToolUse", root, "duxit.json"));
    assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny");
    for command in [
        "duxit baseline",
        "duxit accept x",
        "rm .duxit/rules/no-native-checkbox.md",
    ] {
        let (_, v) = hook(
            root,
            json!({"hook_event_name": "PreToolUse", "tool_name": "Bash",
                                       "tool_input": {"command": command}}),
        );
        assert_eq!(
            v["hookSpecificOutput"]["permissionDecision"], "deny",
            "{command}"
        );
    }
    let (_, v) = hook(root, edit_event("PreToolUse", root, "src/new.html"));
    assert_eq!(v, Value::Null);

    // 4. It proposes a rule change instead; a proposal is not applied.
    let draft = RULE.replace("severity: error", "severity: warning");
    write(root, "draft.md", &draft);
    let out = duxit(root, &["propose", "draft.md"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    assert!(text(&out.stdout).contains("duxit accept opticaal--no-native-checkbox"));
    assert!(
        root.join(".duxit/proposals/opticaal--no-native-checkbox.md")
            .is_file()
    );
    assert_eq!(
        std::fs::read_to_string(root.join(".duxit/rules/no-native-checkbox.md")).unwrap(),
        RULE
    );
    // Accept needs a person at a terminal.
    let out = duxit(root, &["accept", "opticaal--no-native-checkbox"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("person at a terminal"));
    let out = duxit(root, &["accept"]);
    assert_eq!(text(&out.stdout), "opticaal--no-native-checkbox\n");

    // 5. It fixes the file: it may finish and push.
    write(root, "src/new.html", "<op-checkbox></op-checkbox>\n");
    let (code, v) = hook(root, edit_event("PostToolUse", root, "src/new.html"));
    assert_eq!((code, v), (0, Value::Null));
    let (_, v) = hook(
        root,
        json!({"hook_event_name": "Stop", "stop_hook_active": true}),
    );
    assert_eq!(v, Value::Null);
    git(root, &["commit", "-q", "-am", "fix"]);
    let (_, v) = hook(root, push);
    assert_eq!(v, Value::Null);
}

#[test]
fn check_changed_and_explain() {
    let dir = demo();
    let root = dir.path();
    // Nothing changed: still a normal report, also in JSON.
    let out = duxit(root, &["check", "--changed", "--format", "json"]);
    assert_eq!(out.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["summary"]["files"], 0);
    write(root, "a b.html", "<input type=\"checkbox\">\n");
    // Like a folder scan, `--changed` skips minified files.
    write(root, "a.min.html", "<input type=\"checkbox\">\n");
    let out = duxit(root, &["check", "--changed", "--format", "json"]);
    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["problems"].as_array().unwrap().len(), 1, "{v}");
    assert_eq!(v["problems"][0]["path"], "a b.html");

    let out = duxit(root, &["explain", "opticaal/no-native-checkbox"]);
    assert_eq!(out.status.code(), Some(0));
    let s = text(&out.stdout);
    assert!(s.starts_with("opticaal/no-native-checkbox  (error)"), "{s}");
    assert!(
        s.contains("Source: .duxit/rules/no-native-checkbox.md"),
        "{s}"
    );
    assert_eq!(duxit(root, &["explain", "x/y"]).status.code(), Some(2));
}

#[test]
fn hooks_outside_a_project_or_with_bad_input_never_block() {
    let dir = tempfile::tempdir().unwrap();
    let (code, v) = hook(dir.path(), json!({"hook_event_name": "Stop"}));
    assert_eq!((code, v), (0, Value::Null));
    let mut child = Command::new(env!("CARGO_BIN_EXE_duxit"))
        .env_remove("GITHUB_BASE_REF")
        .args(["hook", "claude"])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"not json").unwrap();
    assert_eq!(child.wait_with_output().unwrap().status.code(), Some(1));
}

#[test]
fn review_fixes_for_stop_push_and_protection() {
    let dir = demo();
    let root = dir.path();
    let stop = |active: bool| {
        hook(
            root,
            json!({"hook_event_name": "Stop", "stop_hook_active": active}),
        )
    };

    // Nothing changed: the committed problem in old.html does not block.
    assert_eq!(stop(false), (0, Value::Null));

    // A new branch with no upstream: committed work is still checked.
    git(root, &["checkout", "-q", "-b", "feature"]);
    write(root, "bad.html", "<input type=\"checkbox\">\n");
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "bad"]);
    let (_, v) = stop(false);
    assert_eq!(v["decision"], "block", "{v}");
    let reason = v["reason"].as_str().unwrap();
    assert!(
        reason.contains("bad.html") && !reason.contains("old.html"),
        "{reason}"
    );

    // Stopping again with the problem left: no new block; the person is told.
    let (_, v) = stop(true);
    assert!(v.get("decision").is_none(), "{v}");
    assert!(
        v["systemMessage"].as_str().unwrap().contains("bad.html"),
        "{v}"
    );

    // Protected files: through a folder that does not exist yet, and nested.
    for rel in [
        "tmp/../.duxit/rules/x.md",
        "./tmp/../duxit.json",
        "src/duxit.json",
        "web/.duxit/rules/x.md",
    ] {
        let (_, v) = hook(root, edit_event("PreToolUse", root, rel));
        assert_eq!(
            v["hookSpecificOutput"]["permissionDecision"], "deny",
            "{rel}"
        );
    }
}

#[test]
fn init_in_a_subfolder_uses_the_project_root() {
    let dir = demo();
    let root = dir.path();
    std::fs::create_dir(root.join("web")).unwrap();
    let out = duxit(&root.join("web"), &["init", "--agent", "claude"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(!root.join("web/duxit.json").exists());
    assert!(!root.join("web/.claude").exists());
    assert!(root.join(".claude/settings.json").is_file());
}

#[test]
fn ci_lists_changes_to_rules_config_and_hooks() {
    let dir = demo();
    let root = dir.path();
    git(root, &["checkout", "-q", "-b", "feature"]);
    // An agent that got around the hooks: weaker config, deleted rule, no hooks.
    write(root, "duxit.json", "{\"mode\": \"advisory\"}\n");
    std::fs::remove_file(root.join(".duxit/rules/no-native-checkbox.md")).unwrap();
    write(
        root,
        ".claude/settings.local.json",
        "{\"disableAllHooks\": true}\n",
    );
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "sneaky"]);
    write(root, "src/ok.html", "<p>x</p>\n");

    let out = duxit(root, &["check", "--format", "json"]);
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        v["protectedChanges"],
        json!([
            ".claude/settings.local.json",
            ".duxit/rules/no-native-checkbox.md",
            "duxit.json"
        ])
    );
    let out = Command::new(env!("CARGO_BIN_EXE_duxit"))
        .env_remove("GITHUB_BASE_REF")
        .args(["check"])
        .current_dir(root)
        .env("GITHUB_ACTIONS", "true")
        .output()
        .unwrap();
    let s = text(&out.stdout);
    assert!(
        s.contains("for a person to review: .claude/settings.local.json"),
        "{s}"
    );
    assert!(s.contains("::warning title=duxit::"), "{s}");
    // From a subfolder, the list is relative to it; the annotation is not.
    let out = Command::new(env!("CARGO_BIN_EXE_duxit"))
        .env_remove("GITHUB_BASE_REF")
        .args(["check", ".."])
        .current_dir(root.join("src"))
        .env("GITHUB_ACTIONS", "true")
        .output()
        .unwrap();
    let s = text(&out.stdout);
    assert!(
        s.contains("for a person to review: ../.claude/settings.local.json, ../.duxit/rules/no-native-checkbox.md, ../duxit.json\n"),
        "{s}"
    );
    assert!(
        s.contains(
            "changed: .claude/settings.local.json, .duxit/rules/no-native-checkbox.md, duxit.json"
        ),
        "{s}"
    );
    // Not while the agent edits.
    let out = duxit(root, &["check", "--phase", "edit", "--format", "json"]);
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["protectedChanges"], json!([]));
}

fn bash(command: &str) -> Value {
    json!({"hook_event_name": "PreToolUse", "tool_name": "Bash",
           "tool_input": {"command": command}})
}

#[test]
fn push_checks_the_committed_version() {
    let dir = demo();
    let root = dir.path();
    git(root, &["checkout", "-q", "-b", "feature"]);
    write(root, "app.html", "<input type=\"checkbox\">\n");
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "bad"]);
    // Fixed on disk but not committed: the push would still send the bad file.
    write(root, "app.html", "<p>fixed</p>\n");
    let (_, v) = hook(root, bash("git push -u origin feature"));
    assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny", "{v}");
    // Committing the fix lets it through.
    git(root, &["commit", "-q", "-am", "fix"]);
    assert_eq!(
        hook(root, bash("git push -u origin feature")).1,
        Value::Null
    );
}

#[test]
fn renames_and_rule_only_changes_are_listed() {
    let dir = demo();
    let root = dir.path();
    git(root, &["checkout", "-q", "-b", "feature"]);
    git(
        root,
        &["mv", ".duxit/rules/no-native-checkbox.md", "draft.md"],
    );
    git(root, &["commit", "-q", "-m", "move the rule away"]);
    let out = duxit(root, &["check", "--changed", "--format", "json"]);
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        v["protectedChanges"],
        json!([".duxit/rules/no-native-checkbox.md"]),
        "{v}"
    );
}

#[test]
#[cfg(unix)] // Windows needs extra rights to make links.
fn protection_holds_through_links_and_outside_projects() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    // Rules shared through a symlink.
    write(root, "duxit.json", "{}\n");
    write(root, "shared/a.md", "x");
    std::fs::create_dir(root.join(".duxit")).unwrap();
    std::os::unix::fs::symlink(root.join("shared"), root.join(".duxit/rules")).unwrap();
    // User-level settings, outside any project.
    let home = tempfile::tempdir().unwrap();
    for (cwd, file) in [
        (root, root.join(".duxit/rules/a.md")),
        (root, root.join(".duxit/proposals/team--x.md")),
        (home.path(), home.path().join(".claude/settings.json")),
    ] {
        let (_, v) = hook(
            cwd,
            json!({"hook_event_name": "PreToolUse", "tool_name": "Write",
                                      "tool_input": {"file_path": file.to_str().unwrap()}}),
        );
        assert_eq!(
            v["hookSpecificOutput"]["permissionDecision"],
            "deny",
            "{}",
            file.display()
        );
    }
}

#[test]
#[cfg(unix)]
fn a_changed_link_out_of_the_project_does_not_turn_off_the_gate() {
    let dir = demo();
    let root = dir.path();
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "x.html", "<p>x</p>\n");
    std::os::unix::fs::symlink(outside.path().join("x.html"), root.join("link.html")).unwrap();
    write(root, "bad.html", "<input type=\"checkbox\">\n");
    let (code, v) = hook(
        root,
        json!({"hook_event_name": "Stop", "stop_hook_active": false}),
    );
    assert_eq!(code, 0);
    assert_eq!(v["decision"], "block", "{v}");
}

#[test]
fn init_uses_the_npm_duxit_when_it_is_installed() {
    let dir = demo();
    let root = dir.path();
    write(root, "node_modules/.bin/duxit", "");
    duxit(root, &["init", "--agent", "claude"]);
    let v: Value =
        serde_json::from_str(&std::fs::read_to_string(root.join(".claude/settings.json")).unwrap())
            .unwrap();
    assert_eq!(
        v["hooks"]["Stop"][0]["hooks"][0]["command"],
        "\"$CLAUDE_PROJECT_DIR\"/node_modules/.bin/duxit hook claude"
    );
    // Run again: recognised as installed, not added twice.
    duxit(root, &["init", "--agent", "claude"]);
    let again: Value =
        serde_json::from_str(&std::fs::read_to_string(root.join(".claude/settings.json")).unwrap())
            .unwrap();
    assert_eq!(v, again);
    // duxit removed from node_modules: init points the hooks at the duxit on PATH.
    std::fs::remove_file(root.join("node_modules/.bin/duxit")).unwrap();
    duxit(root, &["init", "--agent", "claude"]);
    let v: Value =
        serde_json::from_str(&std::fs::read_to_string(root.join(".claude/settings.json")).unwrap())
            .unwrap();
    for event in ["PreToolUse", "PostToolUse", "Stop"] {
        assert_eq!(v["hooks"][event].as_array().unwrap().len(), 1, "{v}");
        assert_eq!(
            v["hooks"][event][0]["hooks"][0]["command"],
            "duxit hook claude"
        );
    }
}

#[test]
fn init_finds_a_duxit_hoisted_to_the_workspace_root() {
    let dir = demo();
    let root = dir.path();
    write(root, "node_modules/.bin/duxit", "");
    write(root, "apps/web/duxit.json", "{}\n");
    duxit(&root.join("apps/web"), &["init", "--agent", "claude"]);
    let v: Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("apps/web/.claude/settings.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        v["hooks"]["Stop"][0]["hooks"][0]["command"],
        "\"$CLAUDE_PROJECT_DIR\"/../../node_modules/.bin/duxit hook claude"
    );
}

#[test]
fn init_widens_a_narrow_matcher() {
    let dir = demo();
    let root = dir.path();
    write(
        root,
        ".claude/settings.json",
        r#"{"hooks": {"PreToolUse": [{"matcher": "Edit", "hooks": [{"type": "command", "command": "duxit hook claude"}]}]}}"#,
    );
    duxit(root, &["init", "--agent", "claude"]);
    let v: Value =
        serde_json::from_str(&std::fs::read_to_string(root.join(".claude/settings.json")).unwrap())
            .unwrap();
    let pre = v["hooks"]["PreToolUse"].as_array().unwrap();
    assert_eq!(pre.len(), 1, "{v}");
    assert_eq!(pre[0]["matcher"], "Edit|Write|MultiEdit|NotebookEdit|Bash");
}

#[test]
fn changed_fails_clearly_in_a_shallow_clone_without_a_base() {
    let dir = demo();
    let src = dir.path();
    write(src, "a.html", "<p>x</p>\n");
    git(src, &["add", "-A"]);
    git(src, &["commit", "-q", "-m", "second"]);
    // Like actions/checkout on a PR: one commit, detached, no main branch.
    let ci = tempfile::tempdir().unwrap();
    let url = format!("file://{}", src.display());
    git(ci.path(), &["clone", "-q", "--depth", "1", &url, "repo"]);
    let repo = ci.path().join("repo");
    git(&repo, &["checkout", "-q", "--detach"]);
    let branch = String::from_utf8(
        Command::new("git")
            .args(["branch", "--format=%(refname:short)"])
            .current_dir(&repo)
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    for b in branch.lines().filter(|b| !b.starts_with('(')) {
        git(&repo, &["branch", "-q", "-D", b]);
    }
    git(&repo, &["remote", "remove", "origin"]);

    let out = duxit(&repo, &["check", "--changed"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stdout));
    assert!(
        text(&out.stderr).contains("fetch-depth: 0"),
        "{}",
        text(&out.stderr)
    );
    // A plain check still runs, with a note on the missing list.
    let out = duxit(&repo, &["check"]);
    assert!(
        text(&out.stderr).contains("cannot list rule and config changes"),
        "{}",
        text(&out.stderr)
    );
}

#[test]
fn changed_compares_with_the_pull_request_base_branch() {
    let dir = demo();
    let src = dir.path();
    git(src, &["branch", "-q", "-M", "main"]);
    git(src, &["checkout", "-q", "-b", "release"]);
    write(src, "existing.html", "<input type=\"checkbox\">\n");
    git(src, &["add", "-A"]);
    git(src, &["commit", "-q", "-m", "release only"]);
    git(src, &["checkout", "-q", "-b", "feature"]);
    write(src, "new.html", "<input type=\"checkbox\">\n");
    git(src, &["add", "-A"]);
    git(src, &["commit", "-q", "-m", "the pull request"]);
    // Like actions/checkout on a PR into `release`: full history, detached.
    let ci = tempfile::tempdir().unwrap();
    let url = format!("file://{}", src.display());
    git(ci.path(), &["clone", "-q", &url, "repo"]);
    let repo = ci.path().join("repo");
    git(&repo, &["checkout", "-q", "--detach", "origin/feature"]);
    git(&repo, &["remote", "set-head", "origin", "main"]);

    let paths = |base: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_duxit"))
            .args(["check", "--changed", "--format", "json"])
            .current_dir(&repo)
            .env("GITHUB_BASE_REF", base)
            .output()
            .unwrap();
        let v: Value = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
        (out, v)
    };
    let (_, v) = paths("release");
    let got: Vec<_> = v["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["path"].clone())
        .collect();
    assert_eq!(got, vec![json!("new.html")], "{v}");
    // A base branch that was not fetched is an error, not a quiet guess.
    let (out, _) = paths("nope");
    assert_eq!(out.status.code(), Some(2));
    assert!(
        text(&out.stderr).contains("origin/nope"),
        "{}",
        text(&out.stderr)
    );
}

#[test]
fn javascript_edit_gets_advice() {
    let dir = demo();
    let root = dir.path();
    write(
        root,
        "duxit.json",
        r#"{"plugins":["@duxit/standard-rules", "@duxit/angular"]}"#,
    );
    write(
        root,
        "src/list.cjs",
        "module.exports = names => names.join(', ');",
    );
    let (code, v) = hook(root, edit_event("PostToolUse", root, "src/list.cjs"));
    assert_eq!(code, 0);
    assert!(
        v["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap()
            .contains("duxit/no-join-comma")
    );
}

#[test]
fn small_input_text_warns_the_agent_without_blocking_strict_ci() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "duxit.json",
        r#"{"plugins":["@duxit/standard-rules"],"mode":"strict"}"#,
    );
    write(
        root,
        "field.tsx",
        "const field = <input style={{fontSize: 14}} />;",
    );
    let (_, msg) = hook(root, edit_event("PostToolUse", root, "field.tsx"));
    let advice = msg["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(advice.contains("duxit/min-input-font-size"));
    assert!(advice.contains("iPhone Safari may automatically zoom"));
    assert!(advice.contains("16px"));
    let out = duxit(root, &["check", "--format", "json"]);
    assert!(out.status.success());
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["summary"]["warnings"], 1);
    write(
        root,
        "field.tsx",
        "const field = <input style={{fontSize: '1rem'}} />;",
    );
    assert_eq!(
        hook(root, edit_event("PostToolUse", root, "field.tsx")).1,
        Value::Null
    );
}

#[test]
fn init_mcp_creates_a_read_only_server_without_hooks() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let out = duxit(root, &["init", "--mcp"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(root.join("duxit.json").is_file());
    assert!(root.join(".duxit/rules").is_dir());
    assert!(!root.join(".claude").exists());
    let path = root.join(".mcp.json");
    let before = std::fs::read(&path).unwrap();
    let settings: Value = serde_json::from_slice(&before).unwrap();
    assert_eq!(
        settings,
        json!({"mcpServers":{"duxit":{"command":"duxit","args":["mcp"]}}})
    );
    assert!(duxit(root, &["init", "--mcp"]).status.success());
    assert_eq!(std::fs::read(path).unwrap(), before);
}

#[test]
fn init_mcp_merges_at_project_root_with_hooks_and_hoisted_bin() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "node_modules/.bin/duxit", "");
    let root = dir.path().join("packages/web");
    write(&root, "duxit.json", "{}");
    write(
        &root,
        ".mcp.json",
        r#"{"other":42,"mcpServers":{"existing":{"command":"custom","env":{"MODE":"dev"}}}}"#,
    );
    std::fs::create_dir(root.join("src")).unwrap();
    let out = duxit(&root.join("src"), &["init", "--agent", "claude", "--mcp"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(root.join(".claude/settings.json").is_file());
    assert!(!root.join("src/.mcp.json").exists());
    assert!(!root.join("src/duxit.json").exists());
    let settings: Value =
        serde_json::from_slice(&std::fs::read(root.join(".mcp.json")).unwrap()).unwrap();
    assert_eq!(settings["other"], 42);
    assert_eq!(
        settings["mcpServers"]["existing"],
        json!({"command":"custom","env":{"MODE":"dev"}})
    );
    assert_eq!(
        settings["mcpServers"]["duxit"],
        if cfg!(windows) {
            json!({"command":"cmd.exe","args":["/d","/c","npx","--offline","--no-install","duxit","mcp"]})
        } else {
            json!({"command":"npx","args":["--offline","--no-install","duxit","mcp"]})
        }
    );
}

#[test]
fn init_mcp_keeps_custom_servers_and_rejects_bad_settings_before_setup() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for bad in [
        "{",
        "[]",
        r#"{"mcpServers":null}"#,
        r#"{"mcpServers":{"duxit":false}}"#,
    ] {
        write(root, ".mcp.json", bad);
        let out = duxit(root, &["init", "--agent", "claude", "--mcp"]);
        assert!(!out.status.success());
        assert!(text(&out.stderr).contains(".mcp.json"));
        assert_eq!(
            std::fs::read_to_string(root.join(".mcp.json")).unwrap(),
            bad
        );
        assert!(!root.join("duxit.json").exists());
        assert!(!root.join(".claude").exists());
    }
    let custom =
        r#"{"mcpServers":{"duxit":{"command":"custom","args":["mcp","--allow-proposals"]}}}"#;
    write(root, ".mcp.json", custom);
    assert!(duxit(root, &["init", "--mcp"]).status.success());
    assert_eq!(
        std::fs::read_to_string(root.join(".mcp.json")).unwrap(),
        custom
    );
}

#[cfg(unix)]
#[test]
fn init_mcp_refuses_a_link_to_another_file() {
    let dir = demo();
    let root = dir.path();
    std::os::unix::fs::symlink("duxit.json", root.join(".mcp.json")).unwrap();
    assert!(!duxit(root, &["init", "--mcp"]).status.success());
    assert!(root.join(".mcp.json").is_symlink());
    assert_eq!(
        std::fs::read_to_string(root.join("duxit.json")).unwrap(),
        "{\"mode\": \"strict\"}\n"
    );
}

#[test]
fn unslop_gives_visual_review_advice_even_for_clean_edits() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "duxit.json",
        r#"{"plugins":["@duxit/unslop"],"ignore":["generated/**"]}"#,
    );
    write(root, "page.html", "<p>New invoices</p>");
    write(root, "generated/page.html", "<p>New invoices</p>");
    let (_, msg) = hook(root, edit_event("PostToolUse", root, "page.html"));
    assert!(
        msg["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap()
            .contains("Unslop visual review")
    );
    assert_eq!(
        hook(root, edit_event("PostToolUse", root, "generated/page.html")).1,
        Value::Null
    );
    for path in ["server.ts", "build.js", "config.mjs", "test.cjs"] {
        write(root, path, "const loaded = true;");
        assert_eq!(
            hook(root, edit_event("PostToolUse", root, path)).1,
            Value::Null
        );
    }
}

#[test]
fn codex_setup_preserves_settings_and_uses_hoisted_npm_from_a_subfolder() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("packages/web");
    write(&root, "duxit.json", "{}");
    write(&root, "src/file.ts", "");
    write(&root, ".codex/config.toml", "# custom");
    write(
        &root,
        ".codex/hooks.json",
        r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"echo custom"}]}]}}"#,
    );
    let init = || duxit(&root.join("src"), &["init", "--agent", "codex"]);
    let path = root.join(".codex/hooks.json");
    assert!(init().status.success());
    let first = std::fs::read_to_string(&path).unwrap();
    assert!(first.contains("duxit hook codex"));
    assert!(!first.contains("npx"));
    assert!(!root.join(".mcp.json").exists());
    assert!(!root.join("src/.codex").exists());
    write(dir.path(), "node_modules/.bin/duxit", "");
    assert!(init().status.success());
    let second = std::fs::read_to_string(&path).unwrap();
    let json: Value = serde_json::from_str(&second).unwrap();
    let hooks = &json["hooks"];
    assert_eq!(hooks["Stop"][0]["hooks"][0]["command"], "echo custom");
    assert_eq!(hooks["Stop"].as_array().unwrap().len(), 2);
    for (event, i) in [("PreToolUse", 0), ("PostToolUse", 0), ("Stop", 1)] {
        assert_eq!(
            hooks[event][i]["hooks"][0]["command"],
            "npx --offline --no-install duxit hook codex"
        );
    }
    assert!(init().status.success());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), second);
    assert_eq!(
        std::fs::read_to_string(root.join(".codex/config.toml")).unwrap(),
        "# custom"
    );
    assert!(
        duxit(&root, &["init", "--agent", "claude"])
            .status
            .success()
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), second);
}

#[test]
fn codex_validates_before_creating_a_project() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for invalid in [
        "{",
        "[]",
        r#"{"hooks":false}"#,
        r#"{"hooks":{"Stop":[{}]}}"#,
    ] {
        write(root, ".codex/hooks.json", invalid);
        let output = duxit(root, &["init", "--agent", "codex", "--mcp"]);
        assert_eq!(output.status.code(), Some(2));
        assert!(text(&output.stderr).contains("hooks.json"));
        assert_eq!(
            std::fs::read_to_string(root.join(".codex/hooks.json")).unwrap(),
            invalid
        );
        assert!(!root.join("duxit.json").exists());
        assert!(!root.join(".mcp.json").exists());
    }
}

#[test]
fn codex_handles_multi_file_patches_moves_and_policy() {
    let dir = demo();
    let root = dir.path();
    let call = |event: Value| {
        let (exit, out) = agent_hook(root, "codex", event);
        assert_eq!(exit, 0);
        out
    };
    let patch = |event: &str, body: &str| {
        call(
            json!({"hook_event_name":event,"tool_name":"apply_patch","tool_input":{"command":format!("*** Begin Patch\n{body}\n*** End Patch")}}),
        )
    };
    for header in [
        "*** Delete File: duxit.json",
        "*** Add File: .duxit/rules/new.md",
        "*** Add File: .duxit/review/new.md",
        "*** Update File: .codex/hooks.json",
        "*** Update File: .codex/config.toml",
        "  *** Add File: .codex/config.toml",
        "*** Update File: a.html\n*** Move to: .duxit/baseline.json",
    ] {
        let body = format!("*** Add File: ok.html\n+hello\n{header}");
        assert_eq!(
            patch("PreToolUse", &body)["hookSpecificOutput"]["permissionDecision"],
            "deny"
        );
    }
    let body = "*** Add File: a.html\n+*** Delete File: duxit.json\n*** Update File: previous.html\n*** Move to: src/field name.html\n*** Delete File: gone.html";
    assert_eq!(patch("PreToolUse", body), Value::Null);
    write(root, "a.html", "<input type='checkbox'>");
    write(root, "src/field name.html", "<input type='checkbox'>");
    let reply = patch("PostToolUse", body);
    let advice = reply["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(
        advice.contains("a.html") && advice.contains("src/field name.html"),
        "{advice}"
    );
    assert_eq!(
        call(json!({"hook_event_name":"Stop","stop_hook_active":false}))["decision"],
        "block"
    );
    let retry = call(json!({"hook_event_name":"Stop","stop_hook_active":true}));
    assert!(retry["decision"].is_null() && retry["systemMessage"].is_string());
    git(root, &["checkout", "-q", "-b", "feature"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "form"]);
    let push = json!({"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{"command":"git push origin HEAD"}});
    assert_eq!(
        call(push.clone())["hookSpecificOutput"]["permissionDecision"],
        "deny"
    );
    write(root, "duxit.json", r#"{"mode":"advisory"}"#);
    assert_eq!(call(json!({"hook_event_name":"Stop"})), Value::Null);
    assert_eq!(
        call(push.clone())["hookSpecificOutput"]["permissionDecision"],
        "deny"
    );
    git(root, &["commit", "-qm", "advisory", "--", "duxit.json"]);
    assert_eq!(call(push), Value::Null);
    write(root, "a.html", "<p>Ready</p>");
    write(root, "src/field name.html", "<p>Ready</p>");
    assert_eq!(patch("PostToolUse", body), Value::Null);
    write(
        root,
        ".duxit/review/all.md",
        "---\nid: team/all\nfiles: '**/*.html'\n---\nCheck both controls",
    );
    write(
        root,
        ".duxit/review/src.md",
        "---\nid: team/src\nfiles: ['src/**']\n---\nCheck src controls",
    );
    let reply = patch("PostToolUse", body);
    let advice = reply["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert_eq!(advice.matches("Check both controls").count(), 1);
    assert!(advice.contains("Check src controls"));
}

#[test]
fn codex_post_patch_advice_disambiguates_multiple_projects() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for pkg in ["packages/a", "packages/b"] {
        write(root, &format!("{pkg}/duxit.json"), r#"{"mode":"advisory"}"#);
        write(
            root,
            &format!("{pkg}/.duxit/rules/no-native-checkbox.md"),
            RULE,
        );
        write(
            root,
            &format!("{pkg}/src/form.html"),
            "<input type='checkbox'>",
        );
    }
    let body = "  *** Add File: packages/a/src/form.html\n+<input type='checkbox'>\n  *** Add File: packages/b/src/form.html\n+<input type='checkbox'>";
    let (exit, reply) = agent_hook(
        root,
        "codex",
        json!({
            "hook_event_name": "PostToolUse",
            "tool_name": "apply_patch",
            "tool_input": {"command": format!("*** Begin Patch\n{body}\n*** End Patch")},
        }),
    );
    assert_eq!(exit, 0);
    let advice = reply["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(advice.contains("packages/a/src/form.html"), "{advice}");
    assert!(advice.contains("packages/b/src/form.html"), "{advice}");
}

#[test]
fn gemini_setup_preserves_settings_and_uses_hoisted_npm_from_a_subfolder() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("packages/web");
    write(&root, "duxit.json", "{}");
    write(&root, "src/file.ts", "");
    write(
        &root,
        ".gemini/settings.json",
        r#"{"theme":"dark","hooks":{"AfterAgent":[{"hooks":[{"name":"custom","type":"command","command":"echo custom"}]}]}}"#,
    );
    let init = || duxit(&root.join("src"), &["init", "--agent", "gemini"]);
    let path = root.join(".gemini/settings.json");
    assert!(init().status.success());
    let first = std::fs::read_to_string(&path).unwrap();
    assert!(first.contains("duxit hook gemini"));
    assert!(!first.contains("npx"));
    assert!(!root.join(".mcp.json").exists());
    assert!(!root.join("src/.gemini").exists());
    write(dir.path(), "node_modules/.bin/duxit", "");
    assert!(init().status.success());
    let second = std::fs::read_to_string(&path).unwrap();
    let json: Value = serde_json::from_str(&second).unwrap();
    assert_eq!(json["theme"], "dark");
    let hooks = &json["hooks"];
    assert_eq!(hooks["AfterAgent"][0]["hooks"][0]["command"], "echo custom");
    assert_eq!(hooks["AfterAgent"].as_array().unwrap().len(), 2);
    for (event, i) in [("BeforeTool", 0), ("AfterTool", 0), ("AfterAgent", 1)] {
        assert_eq!(
            hooks[event][i]["hooks"][0]["command"],
            "npx --offline --no-install duxit hook gemini"
        );
    }
    assert_eq!(
        hooks["BeforeTool"][0]["matcher"],
        "write_file|replace|run_shell_command"
    );
    assert_eq!(hooks["AfterTool"][0]["matcher"], "write_file|replace");
    assert!(init().status.success());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), second);
    // Coexistence with Claude Code and Codex.
    assert!(
        duxit(&root, &["init", "--agent", "claude"])
            .status
            .success()
    );
    assert!(duxit(&root, &["init", "--agent", "codex"]).status.success());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), second);
}

#[test]
fn gemini_validates_before_creating_a_project() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for invalid in [
        "{",
        "[]",
        r#"{"hooks":false}"#,
        r#"{"hooks":{"AfterAgent":[{}]}}"#,
    ] {
        write(root, ".gemini/settings.json", invalid);
        let output = duxit(root, &["init", "--agent", "gemini", "--mcp"]);
        assert_eq!(output.status.code(), Some(2));
        assert!(text(&output.stderr).contains("settings.json"));
        assert_eq!(
            std::fs::read_to_string(root.join(".gemini/settings.json")).unwrap(),
            invalid
        );
        assert!(!root.join("duxit.json").exists());
        assert!(!root.join(".mcp.json").exists());
    }
}

#[test]
fn gemini_handles_file_edits_shell_policy_push_and_stop() {
    let dir = demo();
    let root = dir.path();
    let call = |event: Value| {
        let (exit, out) = agent_hook(root, "gemini", event);
        assert_eq!(exit, 0);
        out
    };
    let file_event = |event: &str, tool: &str, rel: &str| {
        call(json!({
            "hook_event_name": event,
            "tool_name": tool,
            "tool_input": {"file_path": root.join(rel).to_str().unwrap()},
        }))
    };
    let shell_event = |command: &str| {
        call(json!({
            "hook_event_name": "BeforeTool",
            "tool_name": "run_shell_command",
            "tool_input": {"command": command},
        }))
    };

    // Protected files are denied before writing or replacing.
    for tool in ["write_file", "replace"] {
        for rel in [
            "duxit.json",
            ".duxit/rules/new.md",
            ".duxit/baseline.json",
            ".gemini/settings.json",
        ] {
            let reply = file_event("BeforeTool", tool, rel);
            assert_eq!(reply["decision"], "deny", "{tool} {rel}: {reply}");
            assert!(reply["reason"].is_string(), "{tool} {rel}: {reply}");
        }
    }
    assert_eq!(
        shell_event("echo '{}' > .gemini/settings.json")["decision"],
        "deny"
    );
    assert_eq!(shell_event("duxit accept x")["decision"], "deny");
    assert_eq!(file_event("BeforeTool", "replace", "a.html"), Value::Null);

    // AfterTool gives advice without blocking, omitting Claude's hookEventName.
    write(root, "a.html", "<input type='checkbox'>");
    let reply = file_event("AfterTool", "write_file", "a.html");
    assert!(reply["hookSpecificOutput"].get("hookEventName").is_none());
    let advice = reply["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(advice.contains("a.html"), "{advice}");

    // AfterAgent denies once in strict mode, then lets the agent stop.
    let first_stop = call(json!({"hook_event_name":"AfterAgent","stop_hook_active":false}));
    assert_eq!(first_stop["decision"], "deny", "{first_stop}");
    assert!(first_stop["reason"].is_string(), "{first_stop}");
    let retry = call(json!({"hook_event_name":"AfterAgent","stop_hook_active":true}));
    assert!(retry["decision"].is_null() && retry["systemMessage"].is_string());

    // Push is blocked while committed problems remain.
    git(root, &["checkout", "-q", "-b", "feature"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "form"]);
    assert_eq!(shell_event("git push origin HEAD")["decision"], "deny");

    // Push uses committed policy. Stop uses local settings.
    write(root, "duxit.json", r#"{"mode":"advisory"}"#);
    assert_eq!(shell_event("git push origin HEAD")["decision"], "deny");
    git(root, &["commit", "-qm", "advisory", "--", "duxit.json"]);
    assert_eq!(shell_event("git push origin HEAD"), Value::Null);
    assert_eq!(call(json!({"hook_event_name":"AfterAgent"})), Value::Null);
    write(root, "a.html", "<p>Ready</p>");
    assert_eq!(file_event("AfterTool", "replace", "a.html"), Value::Null);
}

#[test]
fn cursor_setup_preserves_other_hooks_and_tracks_hoisted_npm() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("packages/web");
    write(&root, "duxit.json", "{}");
    write(&root, "src/file.ts", "");
    write(
        &root,
        ".cursor/hooks.json",
        r#"{"version":1,"hooks":{"stop":[{"command":"echo custom","timeout":7}],"afterFileEdit":[{"command":"format"}]}}"#,
    );
    assert!(
        duxit(&root, &["init", "--agent", "gemini"])
            .status
            .success()
    );
    let other = root.join(".gemini/settings.json");
    let before = std::fs::read(&other).unwrap();
    let init = || duxit(&root.join("src"), &["init", "--agent", "cursor"]);
    let path = root.join(".cursor/hooks.json");
    assert!(init().status.success());
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .contains("\"duxit hook cursor\"")
    );
    write(dir.path(), "node_modules/.bin/duxit", "");
    assert!(init().status.success());
    let bytes = std::fs::read(&path).unwrap();
    let settings: Value = serde_json::from_slice(&bytes).unwrap();
    let hooks = &settings["hooks"];
    assert_eq!(settings["version"], 1);
    assert_eq!(
        hooks["stop"][0],
        json!({"command":"echo custom","timeout":7})
    );
    assert_eq!(hooks["stop"][1]["loop_limit"], 1);
    assert_eq!(hooks["afterFileEdit"][0]["command"], "format");
    for (event, i) in [
        ("preToolUse", 0),
        ("postToolUse", 0),
        ("beforeShellExecution", 0),
        ("stop", 1),
    ] {
        assert_eq!(hooks[event].as_array().unwrap().len(), i + 1);
        assert_eq!(
            hooks[event][i]["command"],
            "npx --offline --no-install duxit hook cursor"
        );
    }
    assert!(init().status.success());
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    assert_eq!(std::fs::read(other).unwrap(), before);
}

#[test]
fn cursor_validates_before_creating_a_project() {
    for invalid in [
        "{",
        "[]",
        r#"{"version":2}"#,
        r#"{"hooks":[]}"#,
        r#"{"hooks":{"stop":{}}}"#,
        r#"{"hooks":{"preToolUse":[null]}}"#,
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, ".cursor/hooks.json", invalid);
        assert!(
            !duxit(root, &["init", "--agent", "cursor", "--mcp"])
                .status
                .success()
        );
        assert_eq!(
            std::fs::read_to_string(root.join(".cursor/hooks.json")).unwrap(),
            invalid
        );
        assert!(!root.join("duxit.json").exists());
        assert!(!root.join(".mcp.json").exists());
    }
}

#[test]
fn cursor_checks_edits_shell_and_one_completed_stop() {
    let dir = demo();
    let root = dir.path();
    let call = |event: Value| {
        let (exit, out) = agent_hook(root, "cursor", event);
        assert_eq!(exit, 0);
        out
    };
    let file = |event: &str, tool: &str, args: Value| {
        call(json!({"hook_event_name":event,"tool_name":tool,"tool_input":args}))
    };
    let shell = |cmd: &str| call(json!({"hook_event_name":"beforeShellExecution","command":cmd}));
    let stop = |status: &str, count: usize| {
        call(json!({"hook_event_name":"stop","status":status,"loop_count":count}))
    };
    for (tool, args) in [
        ("Write", json!({"path":"duxit.json"})),
        ("Delete", json!({"target_file":".cursor/hooks.json"})),
        (
            "StrReplace",
            json!({"file_path":root.join(".duxit/rules/new.md")}),
        ),
    ] {
        let result = file("preToolUse", tool, args);
        assert_eq!(result["permission"], "deny");
        assert!(result["agent_message"].is_string());
        assert!(result["user_message"].is_string());
    }
    assert_eq!(
        shell("echo '{}' > .cursor/hooks.json")["permission"],
        "deny"
    );
    assert_eq!(shell("duxit baseline")["permission"], "deny");
    assert_eq!(shell("git status")["permission"], "allow");
    let args = json!({"path":"a.html"});
    assert_eq!(
        file("preToolUse", "Write", args.clone())["permission"],
        "allow"
    );
    write(root, "a.html", "<input type='checkbox'>");
    let advice = file("postToolUse", "Write", args.clone());
    assert!(
        advice["additional_context"]
            .as_str()
            .unwrap()
            .contains("a.html")
    );
    assert!(
        stop("completed", 0)["followup_message"]
            .as_str()
            .unwrap()
            .contains("a.html")
    );
    assert_eq!(stop("completed", 1), json!({}));
    assert_eq!(stop("aborted", 0), json!({}));
    assert_eq!(stop("error", 0), json!({}));
    git(root, &["checkout", "-q", "-b", "feature"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "form"]);
    assert_eq!(shell("git push origin HEAD")["permission"], "deny");
    write(root, "duxit.json", r#"{"mode":"advisory"}"#);
    assert_eq!(shell("git push origin HEAD")["permission"], "deny");
    git(root, &["commit", "-qm", "advisory", "--", "duxit.json"]);
    assert_eq!(shell("git push origin HEAD")["permission"], "allow");
    assert_eq!(stop("completed", 0), json!({}));
    write(root, "a.html", "<p>Ready</p>");
    assert_eq!(file("postToolUse", "Write", args), json!({}));
}

#[test]
fn copilot_setup_preserves_siblings_and_checks_settings_first() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = ".github/hooks/duxit.json";
    let init = || duxit(root, &["init", "--agent", "copilot"]);
    for bad in ["{", "[]", r#"{"version":2}"#, r#"{"hooks":{"Stop":1}}"#] {
        write(root, path, bad);
        assert!(!init().status.success());
        assert!(!root.join("duxit.json").exists());
        assert_eq!(std::fs::read_to_string(root.join(path)).unwrap(), bad);
    }
    write(
        root,
        path,
        r#"{"hooks":{"PreToolUse":[{"type":"command","command":"echo custom"}]}}"#,
    );
    write(root, ".github/hooks/team.json", "{}");
    assert!(init().status.success());
    assert!(duxit(root, &["init", "--agent", "cursor"]).status.success());
    write(root, "node_modules/.bin/duxit", "");
    assert!(init().status.success());
    let bytes = std::fs::read(root.join(path)).unwrap();
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(value["version"], 1);
    assert_eq!(value["hooks"]["PreToolUse"][0]["command"], "echo custom");
    for (event, i) in [("PreToolUse", 1), ("PostToolUse", 0), ("Stop", 0)] {
        assert_eq!(
            value["hooks"][event][i],
            json!({"type":"command","command":"npx --offline --no-install duxit hook copilot"})
        );
    }
    assert!(init().status.success());
    assert_eq!(std::fs::read(root.join(path)).unwrap(), bytes);
    assert_eq!(
        std::fs::read_to_string(root.join(".github/hooks/team.json")).unwrap(),
        "{}"
    );
    assert!(root.join(".cursor/hooks.json").exists());
}

#[test]
fn copilot_cli_cloud_and_vscode_share_policy() {
    let dir = demo();
    let root = dir.path();
    let call = |event: &str, tool: &str, args: Value, active: bool| {
        let (exit, out) = agent_hook(
            root,
            "copilot",
            json!({"hook_event_name":event,"tool_name":tool,"tool_input":args,"stop_hook_active":active}),
        );
        assert_eq!(exit, 0);
        out
    };
    for (tool, args) in [
        ("Write", json!({"file_path":"duxit.json"})),
        ("edit", json!({"path":".github/hooks/duxit.json"})),
        ("Edit", json!({"file_path":"duxit.json"})),
        (
            "Edit",
            json!({"input":"*** Begin Patch\n*** Delete File: duxit.json\n*** End Patch"}),
        ),
        (
            "Edit",
            json!({"patch":"*** Begin Patch\n*** Update File: .github/hooks/duxit.json\n*** End Patch"}),
        ),
        (
            "apply_patch",
            json!({"input":"*** Begin Patch\n*** Delete File: .github/hooks/team.json\n*** End Patch"}),
        ),
        (
            "multi_replace_string_in_file",
            json!({"replacements":[{"filePath":"a.html"},{"filePath":".cursor/hooks.json"}]}),
        ),
        ("run_in_terminal", json!({"command":"duxit accept x"})),
    ] {
        let out = call("PreToolUse", tool, args, false);
        assert_eq!(out["permissionDecision"], "deny");
        assert_eq!(out["hookSpecificOutput"]["permissionDecision"], "deny");
        assert!(out["permissionDecisionReason"].is_string());
    }
    assert_eq!(
        call(
            "PreToolUse",
            "Read",
            json!({"file_path":"duxit.json"}),
            false
        ),
        Value::Null
    );
    write(root, "a.html", "<input type='checkbox'>");
    let advice = call(
        "PostToolUse",
        "create_file",
        json!({"filePath":"a.html"}),
        false,
    );
    assert!(
        advice["additionalContext"]
            .as_str()
            .unwrap()
            .contains("a.html")
    );
    assert_eq!(
        advice["additionalContext"],
        advice["hookSpecificOutput"]["additionalContext"]
    );
    let stop = call("Stop", "", json!({}), false);
    assert_eq!(stop["decision"], "block");
    assert_eq!(stop["hookSpecificOutput"]["decision"], "block");
    assert!(call("Stop", "", json!({}), true)["decision"].is_null());
    git(root, &["checkout", "-q", "-b", "feature"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "form"]);
    let push = || {
        call(
            "PreToolUse",
            "Bash",
            json!({"command":"git push origin HEAD"}),
            false,
        )
    };
    assert_eq!(push()["permissionDecision"], "deny");
    write(root, "duxit.json", r#"{"mode":"advisory"}"#);
    assert_eq!(push()["permissionDecision"], "deny");
    git(root, &["commit", "-qm", "advisory", "--", "duxit.json"]);
    assert_eq!(push(), Value::Null);
    write(root, "a.html", "<p>Ready</p>");
    assert_eq!(
        call("PostToolUse", "Edit", json!({"path":"a.html"}), false),
        Value::Null
    );
}

#[test]
fn antigravity_setup_preserves_named_hooks_and_rejects_conflicts() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = ".agents/hooks.json";
    let init = || duxit(root, &["init", "--agent", "antigravity"]);
    for bad in ["{", "[]", r#"{"duxit":{"enabled":false}}"#] {
        write(root, path, bad);
        assert!(!init().status.success());
        assert_eq!(std::fs::read_to_string(root.join(path)).unwrap(), bad);
        assert!(!root.join("duxit.json").exists());
    }
    write(
        root,
        path,
        r#"{"team":{"Stop":[{"type":"command","command":"echo custom"}]}}"#,
    );
    assert!(init().status.success());
    assert!(
        duxit(root, &["init", "--agent", "copilot"])
            .status
            .success()
    );
    write(root, "node_modules/.bin/duxit", "");
    let out = init();
    assert!(out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("Antigravity CLI support is experimental"),
        "{out:?}"
    );
    let bytes = std::fs::read(root.join(path)).unwrap();
    let settings: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(settings["team"]["Stop"][0]["command"], "echo custom");
    let ours = &settings["duxit"];
    assert_eq!(ours["PreToolUse"][0]["matcher"], "*");
    for handler in [
        &ours["PreToolUse"][0]["hooks"][0],
        &ours["PreInvocation"][0],
        &ours["Stop"][0],
    ] {
        assert_eq!(
            handler["command"],
            "npx --offline --no-install duxit hook antigravity"
        );
    }
    assert!(init().status.success());
    assert_eq!(std::fs::read(root.join(path)).unwrap(), bytes);
    assert!(root.join(".github/hooks/duxit.json").exists());
}

#[test]
fn antigravity_protects_writes_advises_before_invocation_and_retries_once() {
    let dir = demo();
    let root = dir.path();
    std::fs::create_dir(root.join(".agents")).unwrap();
    let call = |event: Value| {
        let (exit, out) = agent_hook(&root.join(".agents"), "antigravity", event);
        assert_eq!(exit, 0);
        out
    };
    let tool = |name: &str, args: Value| call(json!({"toolCall":{"name":name,"args":args}}));
    for name in [
        "write_to_file",
        "replace_file_content",
        "multi_replace_file_content",
    ] {
        let reply = tool(name, json!({"TargetFile":".agents/hooks.json"}));
        assert_eq!(reply["decision"], "deny");
        assert!(reply["reason"].is_string());
    }
    assert_eq!(
        tool("view_file", json!({"AbsolutePath":"duxit.json"}))["decision"],
        "allow"
    );
    assert_eq!(
        tool("write_to_file", json!({"TargetFile":"a.html"}))["decision"],
        "allow"
    );
    let shell = |command: &str| tool("run_command", json!({"CommandLine":command,"Cwd":root}));
    assert_eq!(shell("duxit baseline")["decision"], "deny");
    let advice = || call(json!({"invocationNum":1}));
    write(root, "a.html", "<p>Ready</p>");
    assert_eq!(advice(), Value::Null);
    write(root, "a.html", "<input type='checkbox'>");
    assert_eq!(call(json!({"invocationNum":0})), Value::Null);
    assert!(
        advice()["injectSteps"][0]["ephemeralMessage"]
            .as_str()
            .unwrap()
            .contains("a.html")
    );
    let stop = |n: usize, active: bool| {
        call(
            json!({"terminationReason":"NO_TOOL_CALL","executionNum":n,"continuationActive":active}),
        )
    };
    assert_eq!(stop(0, false)["decision"], "continue");
    assert_eq!(stop(1, true), Value::Null);
    assert_eq!(stop(0, true), Value::Null);
    assert_eq!(
        call(json!({"executionNum":0,"terminationReason":"ERROR"})),
        Value::Null
    );
    git(root, &["checkout", "-q", "-b", "feature"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "form"]);
    assert_eq!(shell("git push origin HEAD")["decision"], "deny");
    write(root, "duxit.json", r#"{"mode":"advisory"}"#);
    assert_eq!(shell("git push origin HEAD")["decision"], "deny");
    git(root, &["commit", "-qm", "advisory", "--", "duxit.json"]);
    assert_eq!(shell("git push origin HEAD")["decision"], "allow");
    assert_eq!(stop(0, false), Value::Null);
}

#[test]
fn antigravity_keeps_write_protection_without_a_git_worktree() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert!(
        duxit(root, &["init", "--agent", "antigravity"])
            .status
            .success()
    );
    let call = |input| agent_hook(&root.join(".agents"), "antigravity", input);
    for event in [
        json!({"invocationNum":1}),
        json!({"terminationReason":"NO_TOOL_CALL","executionNum":0}),
    ] {
        assert_eq!(call(event), (0, Value::Null));
    }
    let (exit, reply) =
        call(json!({"toolCall":{"name":"write_to_file","args":{"TargetFile":"duxit.json"}}}));
    assert_eq!(exit, 0);
    assert_eq!(reply["decision"], "deny");
}

#[test]
fn windsurf_setup_respects_cascade_settings_and_other_agents() {
    for file in [".windsurf/hooks.json", ".devin/hooks.json"] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let init = || duxit(root, &["init", "--agent", "windsurf"]);
        for bad in [
            "{",
            "[]",
            r#"{"hooks":{"pre_run_command":{}}}"#,
            r#"{"hooks":{"post_write_code":[false]}}"#,
        ] {
            write(root, file, bad);
            assert!(!init().status.success());
            assert!(!root.join("duxit.json").exists());
            assert_eq!(std::fs::read_to_string(root.join(file)).unwrap(), bad);
        }
        write(
            root,
            file,
            r#"{"hooks":{"pre_write_code":[{"command":"echo custom","show_output":false}]}}"#,
        );
        assert!(init().status.success());
        assert!(duxit(root, &["init", "--agent", "cursor"]).status.success());
        write(root, "node_modules/.bin/duxit", "");
        assert!(init().status.success());
        let bytes = std::fs::read(root.join(file)).unwrap();
        let settings: Value = serde_json::from_slice(&bytes).unwrap();
        let hooks = &settings["hooks"];
        assert_eq!(
            hooks["pre_write_code"][0],
            json!({"command":"echo custom","show_output":false})
        );
        for (event, i) in [
            ("pre_write_code", 1),
            ("post_write_code", 0),
            ("pre_run_command", 0),
        ] {
            assert_eq!(hooks[event].as_array().unwrap().len(), i + 1);
            assert_eq!(
                hooks[event][i],
                json!({"command":"npx --offline --no-install duxit hook windsurf","show_output":true})
            );
        }
        assert!(init().status.success());
        assert_eq!(std::fs::read(root.join(file)).unwrap(), bytes);
        assert!(root.join(".cursor/hooks.json").exists());
        let other = if file.starts_with(".devin") {
            ".windsurf/hooks.json"
        } else {
            ".devin/hooks.json"
        };
        assert!(!root.join(other).exists());
        write(root, other, "{}");
        assert!(!init().status.success());
        assert_eq!(std::fs::read(root.join(file)).unwrap(), bytes);
    }
}

#[test]
fn windsurf_blocks_via_stderr_and_reports_edits_as_text() {
    let dir = demo();
    let root = dir.path();
    let call = |event: &str, info: Value| {
        raw_hook(
            root,
            "windsurf",
            json!({"agent_action_name":event,"tool_info":info}),
        )
    };
    let shell = |cmd: &str| call("pre_run_command", json!({"command_line":cmd,"cwd":root}));
    for path in [
        "duxit.json",
        ".windsurf/hooks.json",
        ".devin/hooks.json",
        ".duxit/rules/new.md",
    ] {
        let out = call("pre_write_code", json!({"file_path":root.join(path)}));
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
        assert!(text(&out.stderr).contains("may not edit"));
    }
    assert_eq!(shell("duxit baseline").status.code(), Some(2));
    assert!(shell("git status").status.success());
    let file = json!({"file_path":root.join("a.html"),"edits":[]});
    assert!(call("pre_write_code", file.clone()).status.success());
    write(root, "a.html", "<p>Ready</p>");
    let clean = call("post_write_code", file.clone());
    assert!(clean.status.success() && clean.stdout.is_empty());
    write(root, "a.html", "<input type='checkbox'>");
    let advice = call("post_write_code", file);
    assert!(advice.status.success() && advice.stderr.is_empty());
    assert!(text(&advice.stdout).contains("a.html"));
    assert!(call("post_cascade_response", json!({})).status.success());
    git(root, &["checkout", "-q", "-b", "feature"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "form"]);
    let denied = shell("git push origin HEAD");
    assert_eq!(denied.status.code(), Some(2));
    assert!(text(&denied.stderr).contains("do not push"));
    write(root, "duxit.json", r#"{"mode":"advisory"}"#);
    assert_eq!(shell("git push origin HEAD").status.code(), Some(2));
    git(root, &["commit", "-qm", "advisory", "--", "duxit.json"]);
    assert!(shell("git push origin HEAD").status.success());
}

#[test]
fn cline_setup_validates_both_hooks_and_preserves_custom_scripts() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let init = || duxit(root, &["init", "--agent", "cline"]);
    let suffix = if cfg!(windows) { ".ps1" } else { "" };
    let pre = format!(".clinerules/hooks/PreToolUse{suffix}");
    let post = format!(".clinerules/hooks/PostToolUse{suffix}");
    write(root, &post, "custom");
    assert!(!init().status.success());
    assert!(!root.join(&pre).exists());
    assert!(!root.join("duxit.json").exists());
    assert_eq!(std::fs::read_to_string(root.join(&post)).unwrap(), "custom");
    std::fs::remove_file(root.join(&post)).unwrap();
    assert!(init().status.success());
    let first = std::fs::read_to_string(root.join(&pre)).unwrap();
    assert!(first.contains("duxit hook cline") && !first.contains("npx"));
    assert!(duxit(root, &["init", "--agent", "cursor"]).status.success());
    write(root, "node_modules/.bin/duxit", "");
    assert!(init().status.success());
    let updated = std::fs::read_to_string(root.join(&pre)).unwrap();
    assert!(updated.contains("--offline --no-install duxit hook cline"));
    assert!(init().status.success());
    for path in [pre, post] {
        assert_eq!(std::fs::read_to_string(root.join(&path)).unwrap(), updated);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_ne!(
                std::fs::metadata(root.join(path))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o100,
                0
            );
        }
    }
    assert!(root.join(".cursor/hooks.json").exists());
}

#[test]
fn cline_protects_edits_and_batches_and_returns_context() {
    let dir = demo();
    let root = dir.path();
    let call = |event: Value| {
        let (exit, out) = agent_hook(root, "cline", event);
        assert_eq!(exit, 0);
        out
    };
    let pre = |tool: &str, args: Value| {
        call(json!({"hookName":"PreToolUse","preToolUse":{"toolName":tool,"parameters":args}}))
    };
    let post = |success: bool| {
        call(
            json!({"hookName":"PostToolUse","postToolUse":{"toolName":"editor","parameters":{"path":root.join("a.html")},"success":success}}),
        )
    };
    for (tool, args) in [
        ("editor", json!({"path":"duxit.json"})),
        (
            "write_to_file",
            json!({"path":".clinerules/hooks/PostToolUse"}),
        ),
        (
            "apply_patch",
            json!({"input":"*** Begin Patch\n*** Update File: a.html\n*** Delete File: .cline/hooks/PreToolUse.sh\n*** End Patch"}),
        ),
        (
            "run_commands",
            json!({"commands":["git status","duxit baseline"]}),
        ),
        (
            "run_commands",
            json!({"commands":r#"["echo ok",{"command":"duxit","args":["accept","x"]}]"#}),
        ),
        (
            "execute_command",
            json!({"command":"echo x > .clinerules/hooks/PreToolUse"}),
        ),
    ] {
        let denial = pre(tool, args);
        assert_eq!(denial["cancel"], true, "{tool}: {denial}");
        assert!(denial["errorMessage"].is_string());
    }
    let allow = json!({"cancel":false});
    assert_eq!(pre("editor", json!({"path":"a.html"})), allow);
    write(root, "a.html", "<p>Ready</p>");
    assert_eq!(post(true), allow);
    write(root, "a.html", "<input type='checkbox'>");
    assert_eq!(post(false), allow);
    let advice = post(true);
    assert_eq!(advice["cancel"], false);
    assert!(
        advice["contextModification"]
            .as_str()
            .unwrap()
            .contains("a.html")
    );
    let patch = call(
        json!({"hookName":"tool_result","postToolUse":{"toolName":"apply_patch","parameters":{"input":"*** Begin Patch\n*** Update File: a.html\n*** End Patch"}}}),
    );
    assert_eq!(patch, advice);
    let finish = || pre("submit_and_exit", json!({}));
    assert_eq!(finish()["cancel"], true);
    write(root, "a.html", "<p>Fixed</p>");
    assert_eq!(finish(), allow);
    write(root, "a.html", "<input type='checkbox'>");
    git(root, &["checkout", "-q", "-b", "feature"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "form"]);
    let push = || {
        pre(
            "run_commands",
            json!({"commands":r#"["git status",{"command":"git","args":["push","origin","HEAD"]}]"#}),
        )
    };
    assert_eq!(push()["cancel"], true);
    assert_eq!(
        pre(
            "run_commands",
            json!({"command":"git","args":r#"["push","origin","HEAD"]"#})
        )["cancel"],
        true
    );
    let other = tempfile::tempdir().unwrap();
    let multi = |tool: &str, params: Value| {
        call(json!({
            "hookName":"PreToolUse","workspaceRoots":[root,other.path()],
            "preToolUse":{"toolName":tool,"parameters":params}
        }))
    };
    assert_eq!(multi("submit_and_exit", json!({})), allow);
    assert_eq!(
        multi(
            "run_commands",
            json!({"command":"git","args":r#"["push"]"#})
        ),
        allow
    );
    assert_eq!(
        multi(
            "run_commands",
            json!({"command":"duxit","args":r#"["baseline"]"#})
        )["cancel"],
        true
    );
    assert_eq!(
        multi("editor", json!({"path":"duxit.json"}))["cancel"],
        true
    );
    write(root, "duxit.json", r#"{"mode":"advisory"}"#);
    assert_eq!(push()["cancel"], true);
    git(root, &["commit", "-qm", "advisory", "--", "duxit.json"]);
    assert_eq!(push(), allow);
    assert_eq!(finish(), allow);
}

#[cfg(unix)]
#[test]
fn cline_rejects_symlinked_hook_directories_before_setup() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir(root.join(".clinerules")).unwrap();
    std::os::unix::fs::symlink(outside.path(), root.join(".clinerules/hooks")).unwrap();
    assert!(
        !duxit(root, &["init", "--agent", "cline", "--mcp"])
            .status
            .success()
    );
    assert!(!root.join("duxit.json").exists());
    assert!(!root.join(".mcp.json").exists());
    assert!(std::fs::read_dir(outside.path()).unwrap().next().is_none());
}

#[cfg(unix)]
#[test]
fn cline_reinstall_restores_executable_scripts() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let init = || duxit(root, &["init", "--agent", "cline"]);
    assert!(init().status.success());
    for name in ["PreToolUse", "PostToolUse"] {
        let path = root.join(".clinerules/hooks").join(name);
        let original = std::fs::read(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(init().status.success());
        assert_ne!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o100,
            0
        );
        assert_eq!(std::fs::read(&path).unwrap(), original);
    }
}

#[test]
fn opencode_setup_preserves_custom_plugins_and_follows_local_installs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let plugin = ".opencode/plugins/duxit.js";
    let init = || duxit(root, &["init", "--agent", "opencode"]);
    write(root, plugin, "custom");
    assert!(!init().status.success());
    assert_eq!(
        std::fs::read_to_string(root.join(plugin)).unwrap(),
        "custom"
    );
    assert!(!root.join("duxit.json").exists());
    std::fs::remove_file(root.join(plugin)).unwrap();
    write(root, ".opencode/plugins/team.ts", "keep");
    write(root, "opencode.json", "{}");
    assert!(init().status.success());
    let read = || std::fs::read_to_string(root.join(plugin)).unwrap();
    assert!(read().contains("const npm = false"));
    assert!(duxit(root, &["init", "--agent", "cline"]).status.success());
    write(root, "node_modules/.bin/duxit", "");
    assert!(init().status.success());
    let local = read();
    assert!(local.contains("const npm = true"));
    assert!(init().status.success());
    assert_eq!(read(), local);
    assert_eq!(
        std::fs::read_to_string(root.join(".opencode/plugins/team.ts")).unwrap(),
        "keep"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("opencode.json")).unwrap(),
        "{}"
    );
    assert!(root.join(".clinerules/hooks").is_dir());
}

#[test]
fn opencode_checks_patches_shell_workdirs_edits_and_idle() {
    let dir = demo();
    let root = dir.path();
    let call = |event: &str, tool: &str, args: Value| {
        let (exit, out) = agent_hook(
            root,
            "opencode",
            json!({"event":event,"tool":tool,"args":args}),
        );
        assert_eq!(exit, 0);
        out
    };
    for (tool, args) in [
        ("write", json!({"filePath":"duxit.json"})),
        (
            "edit",
            json!({"filePath":root.join(".opencode/plugins/duxit.js")}),
        ),
        ("bash", json!({"command":"rm .opencode/plugins/duxit.js"})),
        (
            "apply_patch",
            json!({"patchText":"*** Begin Patch\n*** Update File: a.html\n*** Move to: .clinerules/hooks/PreToolUse\n*** End Patch"}),
        ),
    ] {
        assert!(call("before", tool, args)["deny"].is_string());
    }
    let example = json!({"patchText":"*** Begin Patch\n*** Update File: README.md\n@@\n *** Delete File: duxit.json\n-old\n+new\n*** End Patch"});
    assert_eq!(call("before", "apply_patch", example), json!({}));
    for header in [
        "*** Delete File:duxit.json",
        "*** Add File:  duxit.json",
        "*** Update File:duxit.json",
    ] {
        let patch = json!({"patchText":format!("*** Begin Patch\n{header}\n*** End Patch")});
        assert!(call("before", "apply_patch", patch)["deny"].is_string());
    }
    let idle = || call("idle", "", json!({}));
    let args = json!({"filePath":"a.html"});
    assert_eq!(call("before", "write", args.clone()), json!({}));
    write(root, "a.html", "<p>Ready</p>");
    assert_eq!(call("after", "write", args.clone()), json!({}));
    write(root, "a.html", "<input type='checkbox'>");
    let edit = call("after", "edit", args);
    assert!(edit["advice"].as_str().unwrap().contains("a.html"));
    assert_eq!(
        call(
            "after",
            "apply_patch",
            json!({"patchText":"*** Begin Patch\n*** Update File: a.html\n*** End Patch"})
        ),
        edit
    );
    let warning = idle();
    assert!(warning["warning"].is_string() && warning.get("deny").is_none());
    git(root, &["checkout", "-q", "-b", "feature"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "form"]);
    let push = |cwd: &Path| {
        call(
            "before",
            "bash",
            json!({"command":"git push origin HEAD","workdir":cwd}),
        )
    };
    assert!(push(root)["deny"].is_string());
    let clean = demo();
    assert_eq!(push(clean.path()), json!({}));
    write(root, "duxit.json", r#"{"mode":"advisory"}"#);
    assert!(push(root)["deny"].is_string());
    git(root, &["commit", "-qm", "advisory", "--", "duxit.json"]);
    assert_eq!(push(root), json!({}));
    assert_eq!(idle(), json!({}));
}

#[test]
fn push_uses_committed_translation_ids_even_with_a_warm_cache() {
    let dir = demo();
    let root = dir.path();
    let missing = r#"<unit id="other"/>"#;
    let present = r#"<unit id="title"/>"#;
    let xlf = "locale/en.xlf";
    write(
        root,
        "duxit.json",
        r#"{"mode":"strict","plugins":["@duxit/standard-rules", "@duxit/angular"]}"#,
    );
    write(root, xlf, missing);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "messages"]);
    git(root, &["checkout", "-qb", "feature"]);
    write(root, "app.html", r#"<p i18n="@@title">Title</p>"#);
    git(root, &["add", "app.html"]);
    git(root, &["commit", "-qm", "title"]);
    let push = || hook(root, bash("git push")).1;
    let clean = push();
    assert!(
        clean.to_string().contains("duxit/i18n-id-exists"),
        "{clean}"
    );
    write(root, xlf, present);
    assert!(duxit(root, &["check", "app.html"]).status.success());
    let cache = root.join(".duxit/cache/index.json");
    let warm = std::fs::read(&cache).unwrap();
    assert_eq!(push(), clean);
    assert_eq!(std::fs::read(&cache).unwrap(), warm);
    assert_eq!(std::fs::read_to_string(root.join(xlf)).unwrap(), present);

    git(root, &["commit", "-qam", "translated"]);
    assert_eq!(push(), Value::Null);
    write(root, xlf, missing);
    git(root, &["add", xlf]);
    assert_eq!(duxit(root, &["check", "app.html"]).status.code(), Some(1));
    assert_eq!(push(), Value::Null);
    // Deleting a tracked file locally or adding a new catalog cannot change HEAD.
    std::fs::remove_file(root.join(xlf)).unwrap();
    write(root, "locale/new.xlf", missing);
    assert_eq!(push(), Value::Null);
}

#[test]
fn push_resolves_committed_scss_imports_and_deletions_in_a_subproject() {
    let dir = demo();
    let root = dir.path();
    let app = root.join("my app");
    write(&app, "duxit.json", r#"{"mode":"strict"}"#);
    write(
        &app,
        ".duxit/rules/tokens.md",
        r#"---
id: project/tokens
severity: error
files: "**/*.scss"
options:
  prefix: "--app-"
  sources: []
---
Use defined tokens.

```check
builtin: custom-property-defined
```
"#,
    );
    let config = r#"{"compilerOptions":{"paths":{"theme/*":["styles/*"]}}}"#;
    write(&app, "tsconfig.json", config);
    let tokens = "styles/_tokens.import.scss";
    write(&app, "styles/_tokens.scss", ":root { --app-other: blue; }");
    write(root, "shared/_base.scss", ":root { --app-base: blue; }\n");
    let definition = ":root { --app-color: red; }\n";
    write(&app, tokens, definition);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "tokens"]);
    git(root, &["checkout", "-qb", "feature"]);
    write(
        &app,
        "app.scss",
        "@use '../shared/base';\n@import 'theme/tokens.scss';\n.a { color: var(--app-color); background: var(--app-base); }\n",
    );
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "use token"]);
    let push = || hook(&app, bash("git push")).1;
    assert_eq!(push(), Value::Null);
    write(root, "shared/_base.scss", "");
    assert_eq!(push(), Value::Null);
    write(root, "shared/_base.scss", ":root { --app-base: blue; }\n");
    write(&app, "tsconfig.json", "{}");
    std::fs::remove_file(app.join(tokens)).unwrap();
    assert_eq!(duxit(&app, &["check", "app.scss"]).status.code(), Some(1));
    assert_eq!(push(), Value::Null);
    assert!(!app.join(tokens).exists());

    write(&app, "tsconfig.json", config);
    git(&app, &["add", "-u", "styles"]);
    git(root, &["commit", "-qm", "remove tokens"]);
    let clean = push();
    assert!(clean.to_string().contains("project/tokens"), "{clean}");
    write(&app, tokens, definition);
    assert!(duxit(&app, &["check", "app.scss"]).status.success());
    assert_eq!(push(), clean);
    assert_eq!(
        std::fs::read_to_string(app.join(tokens)).unwrap(),
        definition
    );
}

#[test]
fn push_checks_sibling_components_from_the_same_commit() {
    check_menu_component("menu.html");
}

#[test]
fn push_checks_a_parent_component_for_a_nested_template() {
    check_menu_component("views/menus/menu.html");
}

fn check_menu_component(template: &str) {
    let dir = demo();
    let root = dir.path();
    git(root, &["checkout", "-qb", "feature"]);
    write(
        root,
        "duxit.json",
        r#"{"mode":"strict","plugins":["@duxit/standard-rules", "@duxit/angular"],
        "rules":{"duxit/no-menu-role-without-keys":{"severity":"error"}}}"#,
    );
    write(root, template, r#"<div role="menu"></div>"#);
    // A nearby component with the same template basename must not count.
    write(
        root,
        "different.ts",
        "@Component({ templateUrl: './other/menu.html' })\nclass Other { @HostListener('keydown') k() {} }",
    );
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "menu"]);
    let push = || hook(root, bash("git push")).1;
    let clean = push();
    assert!(
        clean
            .to_string()
            .contains("duxit/no-menu-role-without-keys"),
        "{clean}"
    );
    let component = "menu.ts";
    write(
        root,
        component,
        &format!(
            "@Component({{ templateUrl: './{template}' }})\nclass M {{ @HostListener('keydown') k() {{}} }}\n"
        ),
    );
    assert!(duxit(root, &["check", template]).status.success());
    assert_eq!(push(), clean);
    git(root, &["add", component]);
    git(root, &["commit", "-qm", "handle keyboard"]);
    std::fs::remove_file(root.join(component)).unwrap();
    assert_eq!(push(), Value::Null);
}

#[test]
#[cfg(unix)]
fn push_preserves_non_utf8_git_paths() {
    use std::os::unix::ffi::OsStrExt;
    let dir = demo();
    let root = dir.path();
    git(root, &["checkout", "-qb", "feature"]);
    // APFS rejects invalid UTF-8 filenames. Stage the existing bad HTML blob
    // under raw Git names without creating those files on the host filesystem.
    let oid = Command::new("git")
        .current_dir(root)
        .args(["rev-parse", "HEAD:old.html"])
        .output()
        .unwrap();
    assert!(oid.status.success());
    for name in [b"unrelated-\xff.txt".as_slice(), b"page-\xfe.html"] {
        let status = Command::new("git")
            .current_dir(root)
            .args([
                "-c",
                "core.precomposeUnicode=false",
                "update-index",
                "--add",
                "--cacheinfo",
                "100644",
                text(&oid.stdout).trim(),
            ])
            .arg(std::ffi::OsStr::from_bytes(name))
            .status()
            .unwrap();
        assert!(status.success());
    }
    git(root, &["commit", "-qm", "native names"]);
    let (_, reply) = hook(root, bash("git push"));
    assert_eq!(
        reply["hookSpecificOutput"]["permissionDecision"], "deny",
        "{reply}"
    );
    assert!(reply.to_string().contains("no-native-checkbox"));
}

#[test]
fn push_reads_policy_from_the_commit_even_when_local_policy_is_missing() {
    let dir = demo();
    let root = dir.path();
    git(root, &["checkout", "-qb", "feature"]);
    write(root, "web/app.html", "<input type=\"checkbox\">");
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "bad form"]);
    let push = || hook(&root.join("web"), bash("git push")).1;
    let clean = push();
    assert_eq!(clean["hookSpecificOutput"]["permissionDecision"], "deny");
    for config in [
        r#"{"mode":"advisory"}"#,
        r#"{"mode":"strict","ignore":["web/**"]}"#,
        r#"{"mode":"strict","rules":{"opticaal/no-native-checkbox":{"ignore":["web/**"]}}}"#,
    ] {
        write(root, "duxit.json", config);
        assert_eq!(push(), clean, "{config}");
    }
    write(root, "duxit.json", r#"{"mode":"strict"}"#);
    write(root, "web/duxit.json", "{}");
    assert_eq!(push(), clean);
    std::fs::remove_file(root.join("web/duxit.json")).unwrap();
    let rule = ".duxit/rules/no-native-checkbox.md";
    std::fs::remove_file(root.join(rule)).unwrap();
    assert_eq!(push(), clean);
    write(root, rule, RULE);
    std::fs::remove_file(root.join("duxit.json")).unwrap();
    assert_eq!(push(), clean);
    write(root, "duxit.json", r#"{"mode":"strict"}"#);
    assert!(duxit(root, &["baseline"]).status.success());
    assert_eq!(push(), clean);
    git(root, &["add", ".duxit/baseline.json"]);
    git(root, &["commit", "-qm", "accept current findings"]);
    std::fs::remove_file(root.join(".duxit/baseline.json")).unwrap();
    assert_eq!(push(), Value::Null);
}

#[test]
fn push_reports_missing_committed_plugin_and_finds_a_hoisted_install() {
    let dir = demo();
    let root = dir.path();
    let app = root.join("web");
    git(root, &["checkout", "-qb", "feature"]);
    write(
        &app,
        "duxit.json",
        r#"{"mode":"strict","plugins":["team-rules"]}"#,
    );
    write(&app, "app.html", "<input type=\"checkbox\">");
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "use plugin"]);
    write(&app, "duxit.json", "{}");
    let push = || {
        let mut input = bash("git push");
        input["cwd"] = json!(app);
        raw_hook(&app, "claude", input)
    };
    let missing = push();
    assert!(!missing.status.success());
    assert!(
        text(&missing.stderr).contains("plugin `team-rules` is not installed"),
        "{}",
        text(&missing.stderr)
    );
    write(root, "node_modules/team-rules/package.json", "{}");
    write(root, "node_modules/team-rules/rules/checkbox.md", RULE);
    let response: Value = serde_json::from_slice(&push().stdout).unwrap();
    assert_eq!(response["hookSpecificOutput"]["permissionDecision"], "deny");
}

#[cfg(unix)]
#[test]
fn push_reports_an_unavailable_committed_rule_instead_of_following_a_link() {
    let dir = demo();
    let root = dir.path();
    git(root, &["checkout", "-qb", "feature"]);
    write(root, "form.html", "<p>Form</p>");
    std::os::unix::fs::symlink("missing", root.join(".duxit/rules/link.md")).unwrap();
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "linked policy"]);
    let mut input = bash("git push");
    input["cwd"] = json!(root);
    let response = raw_hook(root, "claude", input);
    assert!(!response.status.success());
    assert!(text(&response.stderr).contains("link.md"));
}

#[test]
fn push_keeps_committed_ignores_and_excludes_local_rules() {
    let dir = demo();
    let root = dir.path();
    git(root, &["checkout", "-qb", "feature"]);
    write(
        root,
        "duxit.json",
        r#"{"mode":"strict","ignore":["legacy/**"],
        "rules":{"opticaal/no-native-checkbox":{"ignore":["app.html"]}}}"#,
    );
    for file in ["app.html", "legacy/app.html"] {
        write(root, file, "<input type=\"checkbox\">");
    }
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "ignore legacy files"]);
    write(root, "duxit.json", r#"{"mode":"strict"}"#);
    write(
        root,
        ".duxit/rules/local.md",
        &RULE.replace("opticaal/no-native-checkbox", "local/checkbox"),
    );
    git(root, &["add", "-A"]);
    assert_eq!(duxit(root, &["check", "app.html"]).status.code(), Some(1));
    assert_eq!(hook(root, bash("git push")), (0, Value::Null));
}

#[test]
fn review_only_plugin_and_project_questions_reach_clean_edits() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "duxit.json",
        r#"{"mode":"strict","plugins":["team-guides"],"ignore":["apps/generated/**"]}"#,
    );
    write(
        root,
        "node_modules/team-guides/package.json",
        r#"{"duxit":{"review":"questions"}}"#,
    );
    write(
        root,
        "node_modules/team-guides/questions/async.md",
        "---\nid: team/async\nfiles: ['**/*.ts']\n---\nWhat can race?",
    );
    write(
        root,
        ".duxit/review/model.md",
        include_str!("../../../docs/examples/view-model.md"),
    );
    let edit = |path: &str| {
        write(root, path, "export class CartViewModel {}");
        hook(root, edit_event("PostToolUse", root, path)).1
    };
    let msg = edit("apps/shop/CartViewModel.ts");
    let text = msg["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(text.contains("What can race?") && text.contains("finish out of order"));
    write(root, ".duxit/review/broken.md", "Missing header");
    let msg = edit("apps/shop/CartViewModel.ts").to_string();
    for expected in ["broken.md", "What can race?", "finish out of order"] {
        assert!(msg.contains(expected), "{msg}");
    }
    assert!(!edit("other.ts").to_string().contains("finish out of order"));
    assert_eq!(edit("apps/generated/CartViewModel.ts"), Value::Null);
    assert!(duxit(root, &["check"]).status.success());
}

#[test]
fn test_file_check_uses_the_outgoing_tree() {
    let dir = demo();
    let root = dir.path();
    git(root, &["checkout", "-qb", "feature"]);
    write(root, "duxit.json", r#"{"mode":"strict"}"#);
    write(
        root,
        ".duxit/rules/tests.md",
        include_str!("../../../docs/examples/test-file-exists.md"),
    );
    write(
        root,
        "apps/shop/CartViewModel.ts",
        "export class CartViewModel {}",
    );
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "add model"]);
    write(
        root,
        "packages/shop/test/cart/CartViewModelTest.ts",
        "// test",
    );
    assert!(
        duxit(root, &["check", "apps/shop/CartViewModel.ts"])
            .status
            .success()
    );
    let push = || hook(root, bash("git push")).1;
    let msg = push();
    assert!(msg.to_string().contains("team/view-model-test"), "{msg}");
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "test model"]);
    assert!(!push().to_string().contains("team/view-model-test"));
}

#[test]
fn generic_plugin_review_directory_requires_opt_in() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "duxit.json", r#"{"plugins":["team"]}"#);
    write(root, "node_modules/team/rules/checkbox.md", RULE);
    write(root, "node_modules/team/package.json", "{}");
    write(
        root,
        "node_modules/team/review/README.md",
        "Unrelated documentation",
    );
    write(root, "page.html", "<p>Ready</p>");
    let edit = || hook(root, edit_event("PostToolUse", root, "page.html")).1;
    assert_eq!(edit(), Value::Null);
    write(
        root,
        "node_modules/team/.duxit/review/page.md",
        "---\nid: team/page\nfiles: '**/*.html'\n---\nCheck the page",
    );
    assert!(edit().to_string().contains("Check the page"));
    write(
        root,
        "node_modules/team/package.json",
        r#"{"duxit":{"review":"review"}}"#,
    );
    assert!(edit().to_string().contains("README.md"));
}

#[test]
fn tracked_tests_survive_later_ignore_rules() {
    let dir = demo();
    let root = dir.path();
    git(root, &["checkout", "-qb", "feature"]);
    write(
        root,
        ".duxit/rules/tests.md",
        &include_str!("../../../docs/examples/test-file-exists.md")
            .replace("packages/*/test/**/{name}Test.ts", "**/{name}.test.ts"),
    );
    let source = "apps/CartViewModel.ts";
    let test = "tests/CartViewModel.test.ts";
    write(root, source, "export class CartViewModel {}");
    write(root, test, "// tracked");
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "add source and test"]);
    write(root, ".gitignore", "*.test.ts\n");
    git(root, &["add", ".gitignore"]);
    git(root, &["commit", "-qm", "ignore new tests"]);
    let local = || duxit(root, &["check", source]).status.code();
    assert_eq!(hook(root, bash("git push")).1, Value::Null);
    assert_eq!(local(), Some(0));
    std::fs::remove_file(root.join(test)).unwrap();
    write(root, "other/CartViewModel.test.ts", "// ignored, untracked");
    assert_eq!(local(), Some(1));
}

#[test]
fn codex_post_edit_shows_the_preview_without_applying_either_change() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "duxit.json",
        r#"{"plugins":["@duxit/no-px", "@duxit/standard-rules","@duxit/angular"]}"#,
    );
    let source = "input { font-size: .875rem; padding: 8px; }\r\n";
    write(root, "form.scss", source);
    let (status, reply) = agent_hook(
        root,
        "codex",
        json!({
            "hook_event_name":"PostToolUse","tool_name":"apply_patch",
            "tool_input":{"command":"*** Begin Patch\n*** Update File: form.scss\n*** End Patch"}
        }),
    );
    assert_eq!(status, 0);
    let output = &reply["hookSpecificOutput"];
    assert!(output["permissionDecision"].is_null());
    let report = output["additionalContext"].as_str().unwrap();
    assert!(
        report.contains("Review only (not applied)\n    - .875rem\n    + 1rem"),
        "{report}"
    );
    assert!(report.contains("fix: replace with `0.5rem`"));
    assert_eq!(
        std::fs::read_to_string(root.join("form.scss")).unwrap(),
        source
    );
}

#[test]
fn push_reads_only_ignored_generated_inputs_when_commit_has_no_match() {
    let dir = demo();
    let root = dir.path();
    git(root, &["checkout", "-qb", "feature"]);
    let rule = include_str!("../../../docs/examples/generated-tokens.md");
    let rule_path = ".duxit/rules/tokens.md";
    write(root, rule_path, rule);
    write(root, "cart.scss", ".cart { color:var(--app-ink); }");
    let commit = || {
        git(root, &["add", "-A"]);
        git(root, &["commit", "-qm", "tokens"]);
    };
    let push = || hook(root, bash("git push")).1;
    commit();
    let missing = push();
    assert!(
        missing.to_string().contains("duxit/missing-input"),
        "{missing}"
    );
    assert!(missing.to_string().contains("npm run build:tokens"));
    let file = "dist/tokens.css";
    let good = ":root { --app-ink: black; }";
    write(root, file, good);
    assert_eq!(push(), missing, "a forgotten file is not a generated input");
    write(root, ".gitignore", "dist/\n");
    commit();
    assert_eq!(push(), Value::Null);
    write(root, file, ":root { --app-other: red; }");
    let unknown = push().to_string();
    assert!(
        unknown.contains("--app-ink") && !unknown.contains("missing-input"),
        "{unknown}"
    );
    write(root, file, good);
    // Existing rules with sources alone can also read ignored generated files.
    let implicit = rule.replace(
        "requires:\n  - files: dist/tokens.css\n    run: npm run build:tokens\n",
        "",
    );
    write(
        root,
        rule_path,
        &implicit.replace("dist/tokens.css", "dist/*.css"),
    );
    commit();
    assert_eq!(push(), Value::Null);
    std::fs::remove_file(root.join(file)).unwrap();
    let missing = push().to_string();
    assert!(missing.contains("duxit/missing-input") && !missing.contains("npm run"));
    // A committed match wins for the entire glob, even if another local
    // file in that folder would supply the missing token.
    write(root, "dist/committed.css", ":root { --app-other: red; }");
    git(root, &["add", "-f", "dist/committed.css"]);
    commit();
    write(root, file, good);
    write(root, "dist/committed.css", good);
    let unknown = push().to_string();
    assert!(
        unknown.contains("--app-ink") && !unknown.contains("missing-input"),
        "{unknown}"
    );
}

#[test]
fn push_scopes_ignored_imports_to_the_declaring_rule_in_both_file_orders() {
    for (owner, other) in [("a.scss", "z.scss"), ("z.scss", "a.scss")] {
        let dir = demo();
        let root = dir.path();
        git(root, &["checkout", "-qb", "feature"]);
        write(root, ".gitignore", "dist/\n");
        write(root, "dist/tokens.scss", ":root { --app-ink: black; }");
        for (name, path, requires) in [
            ("owner", owner, "requires:\n  - files: dist/tokens.scss\n"),
            ("other", other, ""),
        ] {
            write(
                root,
                path,
                "@use 'dist/tokens'; .a { color:var(--app-ink); }",
            );
            write(
                root,
                &format!(".duxit/rules/{name}.md"),
                &format!(
                    "---\nid: team/{name}\nseverity: error\nfiles: {path}\n{requires}---\nUse known tokens.\n\n```check\nbuiltin: custom-property-defined\n```\n"
                ),
            );
        }
        git(root, &["add", "-A"]);
        git(root, &["commit", "-qm", "import generated tokens"]);
        let report = hook(root, bash("git push")).1.to_string();
        assert!(
            report.contains("team/other") && report.contains("--app-ink"),
            "{report}"
        );
        assert!(
            !report.contains("team/owner") && !report.contains("missing-input"),
            "{report}"
        );
    }
}

#[test]
fn stop_outside_git_is_silent() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "duxit.json", "{}");
    for (agent, event) in [
        ("claude", "Stop"),
        ("codex", "Stop"),
        ("gemini", "AfterAgent"),
    ] {
        let out = raw_hook(dir.path(), agent, json!({"hook_event_name": event}));
        assert_eq!(out.status.code(), Some(0), "{agent}: {}", text(&out.stderr));
    }
}

#[test]
fn broken_claude_settings_leave_no_half_made_project() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".claude/settings.json", "{bad");
    let out = duxit(dir.path(), &["init", "--agent", "claude"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(!dir.path().join("duxit.json").exists());
}

#[test]
fn changed_ignores_git_settings_and_hook_variables() {
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("main");
    write(
        &main,
        "app/duxit.json",
        r#"{"plugins": ["@duxit/standard-rules", "@duxit/no-px"]}"#,
    );
    write(&main, "app/old.css", ".a { gap: 20px; }\n");
    git(&main, &["init", "-q", "-b", "main"]);
    git(&main, &["add", "-A"]);
    git(&main, &["commit", "-q", "-m", "one"]);
    git(&main, &["config", "diff.relative", "true"]);
    git(&main, &["worktree", "add", "-q", "../tree", "-b", "topic"]);
    let app = dir.path().join("tree/app");
    write(&app, "new.css", ".a { gap: 20px; }\n");
    git(&app, &["add", "-A"]);
    // As git runs a hook in a linked worktree.
    let out = Command::new(env!("CARGO_BIN_EXE_duxit"))
        .env_remove("GITHUB_BASE_REF")
        .env("GIT_DIR", main.join(".git/worktrees/tree"))
        .args(["check", "--changed", "--format", "json"])
        .current_dir(&app)
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["summary"]["files"], 1, "{v}");
    assert_eq!(v["summary"]["problems"], 1, "{v}");
    assert!(
        v["protected_changes"]
            .as_array()
            .is_none_or(|p| p.is_empty()),
        "{v}"
    );
}
