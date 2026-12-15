//! End-to-end tests of the `duxit` binary (PLAN.md §6, Phase 1 acceptance).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus")
        .canonicalize()
        .unwrap()
}

fn duxit(cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_duxit"))
        .args(args)
        .current_dir(cwd)
        .output()
        .unwrap()
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn json(o: &Output) -> serde_json::Value {
    serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}", stdout(o)))
}

/// `(rule, path, line, column)` of each problem.
fn problems(v: &serde_json::Value) -> Vec<(String, String, u64, u64)> {
    v["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["rule"].as_str().unwrap().to_string(),
                p["path"].as_str().unwrap().to_string(),
                p["line"].as_u64().unwrap(),
                p["column"].as_u64().unwrap(),
            )
        })
        .collect()
}

const RULE: &str = include_str!("../../../tests/corpus/.duxit/rules/no-native-checkbox.md");
const ID: &str = "opticaal/no-native-checkbox";

/// A temporary project with the corpus rule and the given files.
fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "duxit.json", "{\"mode\": \"advisory\"}\n");
    write(dir.path(), ".duxit/rules/no-native-checkbox.md", RULE);
    for (path, text) in files {
        write(dir.path(), path, text);
    }
    dir
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn corpus_flags_exactly_the_expected_files() {
    let out = duxit(&corpus(), &["check", "--format", "json"]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    let v = json(&out);
    let errors: Vec<_> = problems(&v).into_iter().filter(|p| p.0 == ID).collect();
    let want = [
        ("html/self-closing.html", 8, 3),
        ("html/self-closing.html", 9, 3),
        // Inline template: the position is in the .ts file.
        ("ts/quoted-template.component.ts", 5, 37),
    ];
    let got: Vec<_> = errors.iter().map(|p| (p.1.as_str(), p.2, p.3)).collect();
    assert_eq!(got, want);
    // Only the malformed files get syntax warnings.
    let warned: Vec<_> = problems(&v)
        .into_iter()
        .filter(|p| p.0 == "duxit/syntax-error")
        .map(|p| p.1)
        .collect();
    assert_eq!(
        warned,
        [
            "html/malformed-bad-block.html",
            "html/malformed-unclosed.html",
            "ts/malformed.ts"
        ]
    );
    assert_eq!(v["summary"]["errors"], 3);
    assert_eq!(v["summary"]["files"], 41);
}

#[test]
fn text_format_and_single_file() {
    let out = duxit(&corpus().join("html"), &["check", "self-closing.html"]);
    assert_eq!(out.status.code(), Some(1));
    let text = stdout(&out);
    assert!(
        text.starts_with(&format!(
            "html/self-closing.html:8:3  error  {ID}  Use `ui-checkbox`"
        )),
        "{text}"
    );
    assert!(
        text.ends_with("2 problems (2 errors, 0 warnings) in 1 file.\n"),
        "{text}"
    );

    let out = duxit(&corpus(), &["check", "html/pipes.html", "ts/routes.ts"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(stdout(&out), "No problems in 2 files.\n");
}

#[test]
fn corpus_rule_fixtures_pass() {
    let out = duxit(&corpus(), &["test-rules"]);
    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
    assert!(stdout(&out).contains(&format!("ok    {ID}  (5 fail fixtures, 3 pass fixtures)")));
}

#[test]
fn deleting_the_check_block_fails_test_rules() {
    let start = RULE.find("```check").unwrap();
    let end = start + RULE[start..].find("```\n\n").unwrap() + 5;
    let broken = format!("{}{}", &RULE[..start], &RULE[end..]);
    assert!(!broken.contains("template.element"));
    let dir = project(&[]);
    write(dir.path(), ".duxit/rules/no-native-checkbox.md", &broken);

    let out = duxit(dir.path(), &["test-rules"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stdout(&out).contains("no ```check block"),
        "{}",
        stdout(&out)
    );
    // `check` refuses to run with a broken rule.
    let out = duxit(dir.path(), &["check"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("no ```check block"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn failing_fixture_fails_test_rules_with_json() {
    let dir = project(&[]);
    write(
        dir.path(),
        ".duxit/rules/no-native-checkbox.md",
        &RULE.replace("input[type=checkbox], ", ""),
    );
    let out = duxit(dir.path(), &["test-rules", "--format", "json"]);
    assert_eq!(out.status.code(), Some(1));
    let v = json(&out);
    assert_eq!(v["summary"]["failed"], 1);
    let failures = v["rules"][0]["failures"].as_array().unwrap();
    assert_eq!(failures.len(), 3, "{failures:?}");
    assert!(
        failures[0]
            .as_str()
            .unwrap()
            .contains("`fail` fixture was not flagged")
    );
}

#[test]
fn ignore_globs_and_inline_templates() {
    let checkbox = "<input type=\"checkbox\">\n";
    let ts = "@Component({\n  selector: 'app-a',\n  template: `\n    <p>æøå</p>\n    <input type=\"radio\">`,\n})\nexport class A {}\n";
    let dir = project(&[
        ("apps/shop/a.html", checkbox),
        ("apps/shop/a.component.ts", ts),
        ("packages/ui/checkbox.html", checkbox),
        ("node_modules/x/y.html", checkbox),
        (".gitignore", "node_modules/\n"),
    ]);
    let out = duxit(dir.path(), &["check", "--format", "json"]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    let got = problems(&json(&out));
    assert_eq!(
        got,
        [
            (ID.into(), "apps/shop/a.component.ts".into(), 5, 5),
            (ID.into(), "apps/shop/a.html".into(), 1, 1),
        ]
    );
}

#[test]
fn escaped_inline_templates_and_let_strings_are_checked() {
    // Escaped quotes in a TS string, after a `\n` escape: Angular sees
    // type="checkbox". The position points at `<input` in the .ts file.
    let ts = "@Component({\n  selector: 'app-a',\n  template: \"<p>\\n</p>\\n<input type=\\\"checkbox\\\">\",\n})\nexport class A {}\n";
    let html = "@let label = 'It\\'s';\n<p>{{ label }}</p>\n<input type=\"radio\">\n";
    let dir = project(&[("a.component.ts", ts), ("b.html", html)]);
    let out = duxit(dir.path(), &["check", "--format", "json"]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    let col = ts.lines().nth(2).unwrap().find("<input").unwrap() as u64 + 1;
    assert_eq!(
        problems(&json(&out)),
        [
            (ID.into(), "a.component.ts".into(), 3, col),
            (ID.into(), "b.html".into(), 3, 1),
        ]
    );
}

#[test]
fn non_utf8_file_is_a_warning_and_others_are_still_checked() {
    let dir = project(&[("good.html", "<input type=\"checkbox\">")]);
    std::fs::write(dir.path().join("latin1.html"), b"<p>caf\xe9</p>").unwrap();
    let out = duxit(dir.path(), &["check", "--format", "json"]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    let got = problems(&json(&out));
    assert_eq!(
        got,
        [
            (ID.into(), "good.html".into(), 1, 1),
            ("duxit/syntax-error".into(), "latin1.html".into(), 1, 1),
        ]
    );
}

#[test]
fn unreadable_folder_is_an_error() {
    let dir = project(&[
        ("a.html", "<b></b>"),
        ("locked/b.html", "<input type=checkbox>"),
    ]);
    let locked = dir.path().join("locked");
    set_mode(&locked, 0o000);
    let readable = std::fs::read_dir(&locked).is_ok(); // true when run as root
    let out = duxit(dir.path(), &["check"]);
    set_mode(&locked, 0o755);
    if readable {
        eprintln!("skipped: running as root, the folder is still readable");
        return;
    }
    assert_eq!(out.status.code(), Some(2), "{}", stdout(&out));
    assert!(stderr(&out).contains("cannot read"), "{}", stderr(&out));
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[cfg(not(unix))]
fn set_mode(_: &Path, _: u32) {}

#[test]
fn syntax_error_rule_can_be_configured() {
    let dir = project(&[("broken/a.html", "<div><p></div>"), ("b.html", "<span>")]);
    let check = |config: &str| {
        write(dir.path(), "duxit.json", config);
        let out = duxit(dir.path(), &["check", "--format", "json"]);
        let v = json(&out);
        (
            out.status.code(),
            problems(&v).into_iter().map(|p| p.1).collect::<Vec<_>>(),
            stderr(&out),
        )
    };
    let (code, paths, _) = check("{}");
    assert_eq!(
        (code, paths),
        (Some(0), vec!["b.html".to_string(), "broken/a.html".into()])
    );
    let (code, paths, err) =
        check(r#"{"rules": {"duxit/syntax-error": {"ignore": ["broken/**"]}}}"#);
    assert_eq!((code, paths), (Some(0), vec!["b.html".to_string()]));
    assert!(!err.contains("not loaded"), "{err}");
    let (code, paths, _) = check(r#"{"rules": {"duxit/syntax-error": {"severity": "off"}}}"#);
    assert_eq!((code, paths), (Some(0), Vec::<String>::new()));
    let (code, _, _) = check(r#"{"rules": {"duxit/syntax-error": {"severity": "error"}}}"#);
    assert_eq!(code, Some(1));
}

#[test]
fn duxit_json_settings_change_severity() {
    let dir = project(&[("a.html", "<input type=\"checkbox\">")]);
    write(
        dir.path(),
        "duxit.json",
        &format!("{{\"rules\": {{\"{ID}\": {{\"severity\": \"warning\"}}}}}}"),
    );
    let out = duxit(dir.path(), &["check"]);
    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
    assert!(stdout(&out).contains("warning  opticaal/no-native-checkbox"));

    write(
        dir.path(),
        "duxit.json",
        &format!("{{\"rules\": {{\"{ID}\": {{\"ignore\": [\"*.html\"]}}, \"acme/typo\": {{}}}}}}"),
    );
    let out = duxit(dir.path(), &["check"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(
        stderr(&out).contains("rule `acme/typo` is not loaded"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn errors_exit_with_2() {
    let dir = tempfile::tempdir().unwrap();
    let out = duxit(dir.path(), &["check"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("no duxit.json found"),
        "{}",
        stderr(&out)
    );

    write(dir.path(), "duxit.json", "{\"mode\": \"loud\"}");
    let out = duxit(dir.path(), &["check"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("/mode"), "{}", stderr(&out));

    write(dir.path(), "duxit.json", "{}");
    let out = duxit(dir.path(), &["check", "missing.html"]);
    assert_eq!(out.status.code(), Some(2));
    let out = duxit(dir.path(), &["check", ".."]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("outside the project"),
        "{}",
        stderr(&out)
    );
    let out = duxit(dir.path(), &["check", "--format", "xml"]);
    assert_eq!(out.status.code(), Some(2));

    // test-rules validates duxit.json too.
    write(dir.path(), "duxit.json", "{\"mode\": \"loud\"}");
    let out = duxit(dir.path(), &["test-rules"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("/mode"), "{}", stderr(&out));
}

#[test]
fn init_creates_a_valid_project_once() {
    let dir = tempfile::tempdir().unwrap();
    let out = duxit(dir.path(), &["init"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(dir.path().join(".duxit/rules").is_dir());
    let out = duxit(dir.path(), &["check"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(stdout(&out), "No problems in 0 files.\n");
    let out = duxit(dir.path(), &["test-rules"]);
    assert_eq!(out.status.code(), Some(0));
    let out = duxit(dir.path(), &["init"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("already exists"));
}

#[test]
#[ignore = "timing: run in the perf CI job (cargo test --release -- --ignored)"]
fn one_file_checks_well_under_100_ms() {
    // The fastest of 5 runs, process start included. Release: ~3 ms on the
    // dev container (docs/phase-1.md). Ignored by default so a loaded
    // runner cannot fail unrelated PRs.
    let best = (0..5)
        .map(|_| {
            let start = std::time::Instant::now();
            let out = duxit(&corpus(), &["check", "html/self-closing.html"]);
            assert_eq!(out.status.code(), Some(1));
            start.elapsed()
        })
        .min()
        .unwrap();
    assert!(best.as_millis() < 100, "{best:?}");
}
