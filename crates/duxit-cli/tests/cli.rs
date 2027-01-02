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
        .env_remove("GITHUB_BASE_REF")
        .args(args)
        .current_dir(cwd)
        // The corpus sits in duxit's own repository: without this, a branch
        // that changes its rules would add a "for a person to review" line.
        .env("GIT_CEILING_DIRECTORIES", corpus().parent().unwrap())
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

const RULE: &str = include_str!(
    "../../../tests/corpus/node_modules/@opticaal/duxit-rules/rules/no-native-checkbox.md"
);
const ID: &str = "opticaal/no-native-checkbox";

/// A temporary project with the corpus rule and the given files.
fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "duxit.json", "{\"mode\": \"strict\"}\n");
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
    let out = duxit(&corpus(), &["check", "--format", "json", "--cap", "0"]);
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
            "scss/malformed.scss",
            "ts/malformed.ts"
        ]
    );
    // Every rule of the corpus project, by count. A change here is a
    // change in what duxit finds: check it by hand.
    let mut counts = std::collections::BTreeMap::new();
    for p in problems(&v) {
        *counts.entry(p.0).or_insert(0) += 1;
    }
    let counts: Vec<(&str, i32)> = counts.iter().map(|(r, n)| (r.as_str(), *n)).collect();
    assert_eq!(
        counts,
        [
            ("duxit/click-needs-button", 1),
            ("duxit/i18n-id-exists", 1),
            ("duxit/no-join-comma", 3),
            ("duxit/no-legacy-animations", 1),
            ("duxit/no-legacy-control-flow", 9),
            ("duxit/no-px", 31),
            ("duxit/no-restricted-import", 2),
            ("duxit/reduced-motion", 2),
            ("duxit/syntax-error", 4),
            ("opticaal/clickable-needs-keyboard", 2),
            ("opticaal/known-op-token", 1),
            ("opticaal/no-native-checkbox", 3),
        ]
    );
    // `duxit-ignore duxit/no-px: ...` in scss/comments.scss.
    assert_eq!(v["summary"]["suppressed"], 1);
    assert_eq!(v["summary"]["files"], 59);
}

#[test]
fn text_format_and_single_file() {
    // Run in html/: paths are relative to it, so they open on click.
    let out = duxit(&corpus().join("html"), &["check", "self-closing.html"]);
    assert_eq!(out.status.code(), Some(1));
    let text = stdout(&out);
    assert!(
        text.starts_with(&format!(
            "self-closing.html:8:3  error  {ID}\n  Use `ui-checkbox`"
        )),
        "{text}"
    );
    assert!(text.contains("\n  why: Use `ui-checkbox` (or `ui-radio-list`, `ui-switch`), never a native checkbox or radio, so styling and accessibility stay consistent across the app.\n  see: ../node_modules/@opticaal/duxit-rules/rules/no-native-checkbox.md\nself-closing.html:9:3"), "{text}");
    assert!(
        text.ends_with(
            "2 problems (2 errors, 0 warnings) in 1 file. Mode strict, phase ci: 2 blocking.\n"
        ),
        "{text}"
    );

    let out = duxit(&corpus(), &["check", "html/bindings.html", "ts/routes.ts"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        stdout(&out),
        "No problems in 2 files. Mode strict, phase ci.\n"
    );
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
    let out = duxit(dir.path(), &["check", "--format", "json", "--cap", "0"]);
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
    let out = duxit(dir.path(), &["check", "--format", "json", "--cap", "0"]);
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
    let out = duxit(dir.path(), &["check", "--format", "json", "--cap", "0"]);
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
    let dir = project(&[("broken/a.html", "<div><b></div>"), ("b.html", "<span>")]);
    let check = |config: &str| {
        write(dir.path(), "duxit.json", config);
        let out = duxit(dir.path(), &["check", "--format", "json", "--cap", "0"]);
        let v = json(&out);
        (
            out.status.code(),
            problems(&v).into_iter().map(|p| p.1).collect::<Vec<_>>(),
            stderr(&out),
        )
    };
    let (code, paths, _) = check(r#"{"mode": "strict"}"#);
    assert_eq!(
        (code, paths),
        (Some(0), vec!["b.html".to_string(), "broken/a.html".into()])
    );
    let (code, paths, err) =
        check(r#"{"mode": "strict", "rules": {"duxit/syntax-error": {"ignore": ["broken/**"]}}}"#);
    assert_eq!((code, paths), (Some(0), vec!["b.html".to_string()]));
    assert!(!err.contains("not loaded"), "{err}");
    let (code, paths, _) =
        check(r#"{"mode": "strict", "rules": {"duxit/syntax-error": {"severity": "off"}}}"#);
    assert_eq!((code, paths), (Some(0), Vec::<String>::new()));
    let (code, _, _) =
        check(r#"{"mode": "strict", "rules": {"duxit/syntax-error": {"severity": "error"}}}"#);
    assert_eq!(code, Some(1));
}

#[test]
fn duxit_json_settings_change_severity() {
    let dir = project(&[("a.html", "<input type=\"checkbox\">")]);
    write(
        dir.path(),
        "duxit.json",
        &format!(
            "{{\"mode\": \"strict\", \"rules\": {{\"{ID}\": {{\"severity\": \"warning\"}}}}}}"
        ),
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
    assert_eq!(
        stdout(&out),
        "No problems in 0 files. Mode advisory, phase ci.\n"
    );
    // Without Angular, `init` turns on only the standard rules.
    let out = duxit(dir.path(), &["test-rules"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(
        stdout(&out).ends_with("All 16 rules passed.\n"),
        "{}",
        stdout(&out)
    );
    let out = duxit(dir.path(), &["init"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("already exists"));
}

#[test]
fn init_adds_the_angular_plugin_only_with_angular() {
    let plugins = |package: &str| {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "package.json", package);
        // A package in a workspace: Angular is listed at the root.
        let app = dir.path().join("apps/web");
        std::fs::create_dir_all(&app).unwrap();
        assert!(duxit(&app, &["init"]).status.success());
        let text = std::fs::read_to_string(app.join("duxit.json")).unwrap();
        serde_json::from_str::<serde_json::Value>(&text).unwrap()["plugins"].clone()
    };
    let both = serde_json::json!(["@duxit/standard-rules", "@duxit/angular"]);
    assert_eq!(
        plugins(r#"{"dependencies": {"@angular/core": "^21"}}"#),
        both
    );
    assert_eq!(
        plugins(r#"{"devDependencies": {"@angular/core": "^21"}}"#),
        both
    );
    let standard = serde_json::json!(["@duxit/standard-rules"]);
    assert_eq!(plugins(r#"{"dependencies": {"vue": "^3"}}"#), standard);
    assert_eq!(plugins("not JSON"), standard);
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

// ---------------------------------------------------------------- Phase 2

/// A rule with severity `warning`, for ordering tests.
const WARN_RULE: &str = "---\nid: acme/no-marquee\nseverity: warning\n---\nNo marquee.\n\n\
    ```check\ntemplate.element: marquee\n```\n\n```fail\n<marquee></marquee>\n```\n\n\
    ```pass\n<p></p>\n```\n";

fn set_config_mode(dir: &Path, mode: &str) {
    write(dir, "duxit.json", &format!("{{\"mode\": \"{mode}\"}}"));
}

/// `(exit code, [(severity, blocking, baselined)])` of `check --phase`.
fn run_phase(dir: &Path, phase: &str) -> (Option<i32>, Vec<(String, bool, bool)>) {
    let out = duxit(
        dir,
        &["check", "--format", "json", "--cap", "0", "--phase", phase],
    );
    let v = json(&out);
    let ps = v["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["severity"].as_str().unwrap().to_string(),
                p["blocking"].as_bool().unwrap(),
                p["baselined"].as_bool().unwrap(),
            )
        })
        .collect();
    (out.status.code(), ps)
}

#[test]
fn every_mode_and_phase_combination() {
    let dir = project(&[
        ("old.html", "<input type=\"checkbox\">\n"),
        ("warn.html", "<marquee></marquee>\n"),
    ]);
    write(dir.path(), ".duxit/rules/no-marquee.md", WARN_RULE);
    // Baseline only old.html's problem: record, then add the new one.
    set_config_mode(dir.path(), "strict");
    std::fs::rename(dir.path().join("warn.html"), dir.path().join("warn.tmp")).unwrap();
    assert_eq!(duxit(dir.path(), &["baseline"]).status.code(), Some(0));
    std::fs::rename(dir.path().join("warn.tmp"), dir.path().join("warn.html")).unwrap();
    write(dir.path(), "new.html", "<input type=\"radio\">\n");

    let s = |sev: &str, blocking, baselined| (sev.to_string(), blocking, baselined);
    for phase in ["edit", "done", "push", "ci"] {
        let blocks = phase != "edit";
        set_config_mode(dir.path(), "advisory");
        assert_eq!(
            run_phase(dir.path(), phase),
            (
                Some(0),
                vec![
                    s("warning", false, false), // new.html
                    s("warning", false, true),  // old.html (baselined)
                    s("warning", false, false), // warn.html
                ]
            ),
            "advisory {phase}"
        );
        set_config_mode(dir.path(), "strict");
        let new = s("error", blocks, false);
        let (code, got) = run_phase(dir.path(), phase);
        assert_eq!(code, Some(if blocks { 1 } else { 0 }), "strict {phase}");
        assert_eq!(
            got,
            vec![new, s("warning", false, true), s("warning", false, false)],
            "strict {phase}"
        );
    }
}

#[test]
fn baseline_survives_unrelated_edits_and_counts_duplicates() {
    let dir = project(&[("a.html", "<p>x</p>\n<input type=\"checkbox\">\n")]);
    let out = duxit(dir.path(), &["baseline"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(
        stdout(&out).contains("Recorded 1 problem in 1 entries"),
        "{}",
        stdout(&out)
    );
    let b: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(dir.path().join(".duxit/baseline.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(b["problems"][0]["rule"], ID);
    assert_eq!(b["problems"][0]["count"], 1);
    assert!(
        b["problems"][0].get("line").is_none(),
        "no line numbers: {b}"
    );
    assert_eq!(duxit(dir.path(), &["check"]).status.code(), Some(0));

    // Lines added above and new whitespace inside the tag: still baselined.
    write(
        dir.path(),
        "a.html",
        "<h1>New</h1>\n<p>x</p>\n\n<input   type=\"checkbox\">\n",
    );
    let out = duxit(dir.path(), &["check"]);
    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
    assert!(
        stdout(&out).contains("a.html:4:1  warning (baseline)"),
        "{}",
        stdout(&out)
    );

    // A second identical problem is new and blocks.
    write(
        dir.path(),
        "a.html",
        "<input type=\"checkbox\">\n<input type=\"checkbox\">\n",
    );
    let (code, got) = run_phase(dir.path(), "ci");
    assert_eq!(code, Some(1));
    assert_eq!(
        got,
        vec![
            ("error".into(), true, false),
            ("warning".into(), false, true)
        ]
    );
}

#[test]
fn bad_baseline_is_an_error() {
    let dir = project(&[]);
    write(
        dir.path(),
        ".duxit/baseline.json",
        "{\"version\": 1, \"problems\": [{}]}",
    );
    let out = duxit(dir.path(), &["check"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("baseline.json"), "{}", stderr(&out));
}

#[test]
fn inline_ignore_needs_a_reason() {
    let html = "<!-- duxit-ignore opticaal/no-native-checkbox: legacy compare toggle -->\n\
                <input type=\"checkbox\">\n\
                <input type=\"radio\"> <!-- duxit-ignore opticaal/no-native-checkbox -->\n\
                <!-- duxit-ignore acme/typo: wrong id -->\n<p></p>\n";
    let ts = "@Component({\n  template: `\n    <!-- duxit-ignore opticaal/no-native-checkbox: design review 12 -->\n    <input type=\"checkbox\">`,\n})\nexport class A {}\n";
    let dir = project(&[("a.html", html), ("b.component.ts", ts)]);
    let out = duxit(dir.path(), &["check", "--format", "json", "--cap", "0"]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    let v = json(&out);
    assert_eq!(
        problems(&v),
        [
            // Without a reason the comment does not apply.
            (ID.into(), "a.html".into(), 3, 1),
            ("duxit/invalid-ignore".into(), "a.html".into(), 3, 22),
            ("duxit/invalid-ignore".into(), "a.html".into(), 4, 1),
        ]
    );
    assert!(
        v["problems"][1]["message"]
            .as_str()
            .unwrap()
            .contains("has no reason"),
        "{v}"
    );
    // Suppressed problems appear in the report, with their reason.
    let sup: Vec<_> = v["suppressed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["path"].as_str().unwrap(),
                s["line"].as_u64().unwrap(),
                s["reason"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        sup,
        [
            ("a.html", 2, "legacy compare toggle"),
            ("b.component.ts", 4, "design review 12")
        ]
    );
    assert_eq!(v["summary"]["suppressed"], 2);
    assert!(
        v["rules"]["duxit/invalid-ignore"]["why"]
            .as_str()
            .unwrap()
            .contains("must say why")
    );

    let text = stdout(&duxit(dir.path(), &["check"]));
    assert!(
        text.contains("Suppressed by duxit-ignore (2):\n  a.html:2  opticaal/no-native-checkbox: legacy compare toggle\n"),
        "{text}"
    );
}

#[test]
fn cap_shows_the_most_severe_first() {
    let many: String = (0..6).map(|_| "<input type=\"checkbox\">\n").collect();
    let dir = project(&[("a.html", &many), ("b.html", "<marquee></marquee>\n")]);
    write(dir.path(), ".duxit/rules/no-marquee.md", WARN_RULE);
    write(
        dir.path(),
        "duxit.json",
        "{\"mode\": \"strict\", \"cap\": 5}",
    );

    // b.html sorts first by path, but its warning comes after the errors.
    let out = duxit(dir.path(), &["check", "--format", "json"]);
    let v = json(&out);
    assert_eq!(v["summary"]["problems"], 7);
    assert_eq!(v["summary"]["shown"], 5);
    assert_eq!(v["summary"]["omitted"], 2);
    assert!(problems(&v).iter().all(|p| p.0 == ID));
    let text = stdout(&duxit(dir.path(), &["check"]));
    assert!(
        text.contains("...and 2 more (showing 5 of 7; use --cap 0 to see all)\n"),
        "{text}"
    );
    // `why` is shown once per rule.
    assert_eq!(text.matches("  why: ").count(), 1, "{text}");

    let v = json(&duxit(
        dir.path(),
        &["check", "--format", "json", "--cap", "0"],
    ));
    let rules: Vec<_> = problems(&v).into_iter().map(|p| p.0).collect();
    assert_eq!(rules.len(), 7);
    assert_eq!(rules[6], "acme/no-marquee");
    let v = json(&duxit(
        dir.path(),
        &["check", "--format", "json", "--cap", "2"],
    ));
    assert_eq!(v["summary"]["shown"], 2);
}

#[test]
fn rule_options_are_declared_and_typed() {
    let with_options = RULE.replace(
        "fix: none\n",
        "fix: none\noptions:\n  allow: []\n  maxDepth: 3\n",
    );
    let dir = project(&[("a.html", "<b></b>")]);
    write(
        dir.path(),
        ".duxit/rules/no-native-checkbox.md",
        &with_options,
    );
    let cfg = |rules: &str| {
        write(
            dir.path(),
            "duxit.json",
            &format!("{{\"rules\": {{\"{ID}\": {rules}}}}}"),
        );
        duxit(dir.path(), &["check"])
    };
    assert_eq!(
        cfg(r#"{"allow": ["1px"], "maxDepth": 5}"#).status.code(),
        Some(0)
    );
    let out = cfg(r#"{"alow": ["1px"]}"#);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("unknown option `alow` (options: allow, maxDepth)"),
        "{}",
        stderr(&out)
    );
    let out = cfg(r#"{"maxDepth": "deep"}"#);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("expected a number, found a string"),
        "{}",
        stderr(&out)
    );
    // A rule with no options rejects any.
    write(dir.path(), ".duxit/rules/no-native-checkbox.md", RULE);
    let out = cfg(r#"{"allow": []}"#);
    assert!(
        stderr(&out).contains("unknown option `allow` (it has none)"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn broken_baseline_can_be_rebuilt() {
    let dir = project(&[("a.html", "<input type=\"checkbox\">\n")]);
    write(dir.path(), ".duxit/baseline.json", "{bad");
    let out = duxit(dir.path(), &["baseline"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(duxit(dir.path(), &["check"]).status.code(), Some(0));
}

#[test]
fn invalid_ignore_is_never_baselined() {
    let dir = project(&[("a.html", "<!-- duxit-ignore acme/typo: r -->\n<p></p>\n")]);
    let out = duxit(dir.path(), &["baseline"]);
    assert!(
        stdout(&out).contains("Recorded 0 problems"),
        "{}",
        stdout(&out)
    );
    let (code, got) = run_phase(dir.path(), "ci");
    assert_eq!(code, Some(1));
    assert_eq!(got, vec![("error".into(), true, false)]);
}

#[test]
fn directives_are_checked_in_files_no_rule_applies_to() {
    let rule = RULE.replace(
        "files: [\"**/*.html\", \"**/*.ts\"]",
        "files: [\"**/*.html\"]",
    );
    assert_ne!(rule, RULE, "the rule's front matter changed");
    let dir = project(&[("a.ts", "// duxit-ignore typo/rule: legacy\nconst a = 1;\n")]);
    write(dir.path(), ".duxit/rules/no-native-checkbox.md", &rule);
    let out = duxit(dir.path(), &["check", "--format", "json"]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert_eq!(
        problems(&json(&out)),
        [("duxit/invalid-ignore".into(), "a.ts".into(), 1, 1)]
    );
    // The same with the only rule turned off.
    let dir = project(&[("a.ts", "// duxit-ignore typo/rule: legacy\nconst a = 1;\n")]);
    write(
        dir.path(),
        "duxit.json",
        &format!("{{\"mode\": \"strict\", \"rules\": {{\"{ID}\": {{\"severity\": \"off\"}}}}}}"),
    );
    assert_eq!(duxit(dir.path(), &["check"]).status.code(), Some(1));
}

#[test]
fn ignore_with_no_rule_id_before_the_colon_is_reported() {
    let dir = project(&[(
        "a.html",
        "<!-- duxit-ignore: legacy -->\n<p></p>\n<!-- duxit-ignored: text -->\n",
    )]);
    let out = duxit(dir.path(), &["check", "--format", "json"]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    let v = json(&out);
    assert_eq!(
        problems(&v),
        [("duxit/invalid-ignore".into(), "a.html".into(), 1, 1)]
    );
    assert!(
        v["problems"][0]["message"]
            .as_str()
            .unwrap()
            .contains("names no rule"),
        "{v}"
    );
}

#[test]
fn stacked_and_commented_ignores_reach_the_code() {
    let dir = project(&[(
        "a.html",
        "<!-- duxit-ignore acme/no-marquee: legacy -->\n\
         <!-- duxit-ignore opticaal/no-native-checkbox: reason\n     continued -->\n\
         <!-- why this is here -->\n\
         <input type=\"checkbox\"><marquee></marquee>\n",
    )]);
    write(dir.path(), ".duxit/rules/no-marquee.md", WARN_RULE);
    let out = duxit(dir.path(), &["check", "--format", "json"]);
    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
    let v = json(&out);
    assert!(problems(&v).is_empty(), "{v}");
    assert_eq!(v["summary"]["suppressed"], 2);
}

#[test]
fn syntax_error_fingerprint_follows_the_source() {
    let dir = project(&[]);
    write(
        dir.path(),
        "duxit.json",
        r#"{"mode": "strict", "rules": {"duxit/syntax-error": {"severity": "error"}}}"#,
    );
    let file = |a: &str, b: &str| {
        write(
            dir.path(),
            "a.component.ts",
            &format!(
                "@Component({{ template: `{a}` }})\nexport class A {{}}\n\
                 @Component({{ template: `{b}` }})\nexport class B {{}}\n"
            ),
        );
    };
    file("<div><i></div>", "<div></div>");
    let first = json(&duxit(dir.path(), &["check", "--format", "json"]));
    assert_eq!(duxit(dir.path(), &["baseline"]).status.code(), Some(0));
    // Fixed in A, the same diagnostic in B: new, so it blocks.
    file("<div></div>", "<div><b></div>");
    let out = duxit(dir.path(), &["check", "--format", "json"]);
    let second = json(&out);
    assert_eq!(
        first["problems"][0]["message"],
        second["problems"][0]["message"]
    );
    assert_eq!(out.status.code(), Some(1), "{second}");
    assert_eq!(second["problems"][0]["line"], 3);
    // The wording is not part of the fingerprint: another error in the file
    // adds "(+1 more)" to the message of the first.
    write(dir.path(), "a.component.ts", "");
    let one = "<p =\"x\"></p>\n";
    write(dir.path(), "b.html", one);
    let first = json(&duxit(dir.path(), &["check", "--format", "json"]));
    write(dir.path(), "b.html", &format!("{one}{one}"));
    let second = json(&duxit(dir.path(), &["check", "--format", "json"]));
    let (first, second) = (&first["problems"][0], &second["problems"][0]);
    assert_ne!(first["message"], second["message"], "{first} {second}");
    assert_eq!(first["fingerprint"], second["fingerprint"]);
}

#[test]
fn builtin_rule_ids_are_reserved() {
    for id in ["duxit/invalid-ignore", "duxit/syntax-error"] {
        let dir = project(&[]);
        write(
            dir.path(),
            ".duxit/rules/no-native-checkbox.md",
            &RULE.replace(ID, id),
        );
        let out = duxit(dir.path(), &["check"]);
        assert_eq!(out.status.code(), Some(2), "{id}: {}", stdout(&out));
        assert!(
            stderr(&out).contains(&format!("rule id `{id}` is reserved")),
            "{}",
            stderr(&out)
        );
    }
}

#[test]
fn options_of_disabled_rules_are_checked() {
    let dir = project(&[]);
    write(
        dir.path(),
        ".duxit/rules/no-native-checkbox.md",
        &RULE.replace("fix: none\n", "fix: none\noptions:\n  allow: []\n"),
    );
    for (opts, err) in [
        (r#""alow": []"#, "unknown option `alow`"),
        (r#""allow": true"#, "expected an array, found a boolean"),
    ] {
        write(
            dir.path(),
            "duxit.json",
            &format!("{{\"rules\": {{\"{ID}\": {{\"severity\": \"off\", {opts}}}}}}}"),
        );
        let out = duxit(dir.path(), &["check"]);
        assert_eq!(out.status.code(), Some(2), "{opts}");
        assert!(stderr(&out).contains(err), "{}", stderr(&out));
    }
}

#[test]
fn json_keeps_the_rule_severity_and_caps_suppressed() {
    let ignored =
        "<!-- duxit-ignore opticaal/no-native-checkbox: r -->\n<input type=\"checkbox\">\n";
    let dir = project(&[(
        "a.html",
        &format!("{ignored}{ignored}<input type=\"radio\">\n"),
    )]);
    set_config_mode(dir.path(), "advisory");
    let v = json(&duxit(
        dir.path(),
        &["check", "--format", "json", "--cap", "1"],
    ));
    assert_eq!(v["problems"][0]["severity"], "warning");
    assert_eq!(v["problems"][0]["ruleSeverity"], "error");
    assert_eq!(v["suppressed"].as_array().unwrap().len(), 1);
    assert_eq!(v["summary"]["suppressed"], 2);
}

#[test]
fn explicit_non_template_files_are_not_scanned_for_ignores() {
    let note = "<!-- duxit-ignore -->\n// duxit-ignore acme/typo\n";
    let dir = project(&[("README.md", note), ("notes.txt", note)]);
    let out = duxit(dir.path(), &["check", "README.md", "notes.txt"]);
    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
}

#[test]
fn test_rules_rejects_built_in_ids() {
    let dir = project(&[]);
    write(
        dir.path(),
        ".duxit/rules/no-native-checkbox.md",
        &RULE.replace(ID, "duxit/invalid-ignore"),
    );
    let out = duxit(dir.path(), &["test-rules"]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(
        stdout(&out).contains("reserved for a built-in rule"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn leading_ignore_with_code_after_it_covers_only_its_line() {
    let html = format!(
        "<!-- duxit-ignore {ID}: legacy --> <input type=\"checkbox\">\n<input type=\"checkbox\">\n"
    );
    let dir = project(&[("a.html", &html)]);
    let out = duxit(dir.path(), &["check", "--format", "json"]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    let v = json(&out);
    assert_eq!(problems(&v), [(ID.into(), "a.html".into(), 2, 1)]);
    assert_eq!(v["suppressed"][0]["line"], 1);
}

/// A project with the built-in plugin and no project rules.
fn pack_project(files: &[(&str, &str)], config: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "duxit.json", config);
    for (path, text) in files {
        write(dir.path(), path, text);
    }
    dir
}

#[test]
fn a_rule_value_can_be_a_severity() {
    let dir = pack_project(
        &[("a.css", ".a { gap: 3px; transition: gap 1s; }\n")],
        r#"{"mode": "strict", "plugins": ["@duxit/no-px", "@duxit/standard-rules", "@duxit/angular"],
            "rules": {"duxit/no-px": "off", "duxit/reduced-motion": "error"}}"#,
    );
    let v = json(&duxit(dir.path(), &["check", "--format", "json"]));
    assert_eq!(v["problems"].as_array().unwrap().len(), 1, "{v}");
    assert_eq!(v["problems"][0]["rule"], "duxit/reduced-motion");
    assert_eq!(v["problems"][0]["severity"], "error");
}

#[test]
fn no_px_can_allow_properties() {
    let css = ".a { border: 2px solid; BORDER-TOP-WIDTH: 3px; outline: 2px solid; --line: 4px;\n\
               gap: 2px; border-radius: 5px; outline-offset: 6px; --line-gap: 7px; top: 1px; }\n\
               @media (min-width: 8px) { .b { border: calc(1px + 2px) solid; } }\n\
               .c { border: { width: 2px; top: { width: 3px; } radius: 9px; } a:hover { border: 2px; } }\n";
    let dir = pack_project(
        &[("a.scss", css)],
        r#"{"plugins": ["@duxit/no-px", "@duxit/standard-rules", "@duxit/angular"], "rules": {"duxit/no-px":
            {"allow": ["1px"], "allowProperties": ["border", "outline", "--line"]}}}"#,
    );
    let v = json(&duxit(
        dir.path(),
        &["check", "--format", "json", "--cap", "0"],
    ));
    let found: Vec<_> = v["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["message"].as_str().unwrap()[1..4].to_string())
        .collect();
    assert_eq!(found, ["2px", "5px", "6px", "7px", "8px", "9px"]);
}

#[test]
fn no_px_reads_inline_styles_in_scripts() {
    let js = r#"el("div", { style: "margin-top:1px" });
el("div", { style: { marginTop: "2px", gap: ok ? 0 : on && "2.5px" } });
node.style.paddingTop = "3px"; node.style.cssText = `top:4px;left:${x}px`;
node.style.setProperty("gap", "5px"); node.setAttribute("style", 'content:"\'";gap:6px');
node.style = "border: 7px solid; gap: 8px";
document.querySelector(".a").style.setProperty("margin", "11px"); els[0]?.style.setProperty("--myVar", "12px");
el("div", { style: `${a} margin: 13px; ${b} ${c}; ${d}: 1rem; width: ${w}px; ${e}` }); a.style["margin-top"] = "14px";
Object.assign(el.style, { left: "15px" }, ok && { top: "16px" }); Object.assign(style2, { left: "0px" });
// Not styles:
x.style.setProperty("a:1px;b", "0px"); t({ style: { small: "Small (0px)", description: "Width, 0px" } });
el("div", { title: "0px", style: "about 0px wide", "data-style": "gap:0px" });
const css = "gap:0px"; log("0px"); config.width = "0px"; map.setProperty("gap", "0px");
"#;
    let dir = pack_project(
        &[
            ("a.js", js),
            ("a.test.js", "x.style.gap = '0px';\n"),
            (
                "b.tsx",
                "export const a = <b style={{ gap: '9px' }}><i style=\"gap: 9.5px\" /></b>;\n",
            ),
            ("c.vue", "<script>\nx.style.gap = '10px';\n</script>\n"),
        ],
        r#"{"plugins": ["@duxit/no-px", "@duxit/standard-rules", "@duxit/angular"], "rules": {"duxit/no-px": {"allowProperties": ["border", "--myVar"]}}}"#,
    );
    let v = json(&duxit(
        dir.path(),
        &["check", "--format", "json", "--cap", "0"],
    ));
    let found: Vec<_> = v["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            assert!(p["fix"].is_null(), "{p}");
            let message = p["message"].as_str().unwrap();
            (
                p["line"].as_u64().unwrap(),
                message.split('`').nth(1).unwrap(),
            )
        })
        .collect();
    let expected = [
        (1, "1px"),
        (2, "2px"),
        (2, "2.5px"),
        (3, "3px"),
        (3, "4px"),
        (4, "5px"),
        (4, "6px"),
        (5, "8px"),
        (6, "11px"),
        (7, "13px"),
        (7, "14px"),
        (8, "15px"),
        (8, "16px"),
        (1, "9px"),
        (1, "9.5px"),
        (2, "10px"),
    ];
    assert_eq!(found, expected);
    let first = &v["problems"][0];
    assert_eq!(
        (&first["column"], &first["endColumn"]),
        (&32.into(), &35.into())
    );
}

#[test]
fn fix_turns_half_a_px_into_rem() {
    let dir = pack_project(
        &[(
            "a.css",
            ".a { letter-spacing: .5px; margin: -0.5px; }\n.b{margin:1px.5px}\n",
        )],
        r#"{"plugins": ["@duxit/no-px", "@duxit/standard-rules", "@duxit/angular"]}"#,
    );
    duxit(dir.path(), &["check", "--fix"]);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.css")).unwrap(),
        ".a { letter-spacing: 0.03125rem; margin: -0.03125rem; }\n.b{margin:0.0625rem 0.03125rem}\n"
    );
}

#[test]
fn fix_turns_px_into_rem_where_it_is_exact() {
    let scss = ".a { padding: 24px 3px; margin: -8px; border: 1px solid; gap: 5px; }\n\
                @media (min-width: 768px) { .a { top: 0px; } }\n";
    let dir = pack_project(
        &[("a.scss", scss), ("b.scss", ".b { width: 7px; }\n")],
        r#"{"mode": "strict", "plugins": ["@duxit/no-px", "@duxit/standard-rules", "@duxit/angular"],
            "rules": {"duxit/no-px": {"allow": ["1px"], "base": 16},
                      "duxit/reduced-motion": {"severity": "off"}}}"#,
    );
    let out = duxit(dir.path(), &["check", "--format", "json", "--cap", "0"]);
    assert_eq!(out.status.code(), Some(1));
    let v = json(&out);
    let fixes: Vec<_> = v["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["fix"].as_str().unwrap_or("-").to_string())
        .collect();
    // 768px is in a media query: reported, not fixed.
    assert_eq!(
        fixes,
        [
            "1.5rem",
            "0.1875rem",
            "-0.5rem",
            "0.3125rem",
            "-",
            "0rem",
            "0.4375rem"
        ]
    );
    let text = stdout(&duxit(dir.path(), &["check", "a.scss"]));
    assert!(
        text.contains("  fix: replace with `1.5rem` (rerun the same check with --fix)\n"),
        "{text}"
    );

    let out = duxit(dir.path(), &["check", "--fix", "a.scss"]);
    assert_eq!(stderr(&out), "duxit: fixed 5 problems in 1 file.\n");
    assert_eq!(out.status.code(), Some(1), "the media query px is left");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.scss")).unwrap(),
        ".a { padding: 1.5rem 0.1875rem; margin: -0.5rem; border: 1px solid; gap: 0.3125rem; }\n\
         @media (min-width: 768px) { .a { top: 0rem; } }\n"
    );
    // Only the files checked are fixed.
    assert_eq!(
        std::fs::read_to_string(dir.path().join("b.scss")).unwrap(),
        ".b { width: 7px; }\n"
    );
}

#[test]
fn plugins_load_from_node_modules_and_missing_ones_are_errors() {
    let js_rule = "---\nid: acme/no-marquee\nseverity: error\n---\nNo marquee.\n\n\
        ```check\njs: check\n```\n\n```js rule\nfunction check(file, report) {\n\
        for (const el of file.elements) if (el.name === 'marquee') report(el, 'no marquee');\n}\n```\n\n\
        ```fail\n<marquee>x</marquee>\n```\n\n```pass\n<p>x</p>\n```\n";
    let dir = pack_project(
        &[
            (
                "a.html",
                "<p *ngIf=\"x\">{{ xs.join(', ') }}</p>\n<marquee>hi</marquee>\n",
            ),
            // Installed in a parent's node_modules, as in a monorepo.
            (
                "node_modules/@acme/rules/package.json",
                r#"{"name": "@acme/rules", "duxit": {"rules": "lint"}}"#,
            ),
            ("node_modules/@acme/rules/lint/no-marquee.md", js_rule),
        ],
        r#"{"plugins": ["@duxit/standard-rules", "@duxit/angular", "@acme/rules"]}"#,
    );
    let out = duxit(dir.path(), &["check", "--format", "json"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "advisory mode: {}",
        stderr(&out)
    );
    let rules: Vec<_> = problems(&json(&out)).into_iter().map(|p| p.0).collect();
    assert_eq!(
        rules,
        [
            "duxit/no-legacy-control-flow",
            "duxit/no-join-comma",
            "acme/no-marquee",
            "duxit/no-obsolete-html"
        ]
    );
    let text = stdout(&duxit(dir.path(), &["check"]));
    assert!(
        text.contains("see: @duxit/angular/no-legacy-control-flow.md"),
        "{text}"
    );
    // The plugin's rules are tested like the project's.
    let out = duxit(dir.path(), &["test-rules"]);
    assert!(
        stdout(&out).contains("ok    acme/no-marquee"),
        "{}",
        stdout(&out)
    );

    // A plugin that is not installed stops the check: its rules must not
    // quietly stop running.
    write(dir.path(), "duxit.json", r#"{"plugins": ["@acme/gone"]}"#);
    let out = duxit(dir.path(), &["check"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("plugin `@acme/gone` is not installed"),
        "{}",
        stderr(&out)
    );
    // A plugin may not claim duxit's own ids.
    write(dir.path(), "duxit.json", r#"{"plugins": ["@acme/rules"]}"#);
    write(
        dir.path(),
        "node_modules/@acme/rules/lint/no-marquee.md",
        &js_rule.replace("acme/no-marquee", "duxit/no-marquee"),
    );
    let out = duxit(dir.path(), &["check"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("may not use the `duxit/` prefix"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn scss_imports_resolve_through_load_paths_and_cache() {
    let dir = pack_project(
        &[
            ("libs/theme/_tokens.scss", ":root { --op-a: 1rem; }\n"),
            (
                "app/a.scss",
                "@use 'tokens';\n.a { margin: var(--op-a); padding: var(--op-b); }\n",
            ),
            (
                ".duxit/rules/known.md",
                "---\nid: acme/known\nseverity: error\nfiles: \"**/*.scss\"\noptions:\n  prefix: \"--op-\"\n  sources: []\n---\nWhy.\n\n\
                 ```check\nbuiltin: custom-property-defined\n```\n\n```fail scss\n.a { color: var(--op-x); }\n```\n\n\
                 ```pass scss\n.a { color: var(--other); }\n```\n",
            ),
        ],
        r#"{"mode": "strict", "scss": {"loadPaths": ["libs/theme"]}}"#,
    );
    let out = duxit(dir.path(), &["check", "--format", "json"]);
    assert_eq!(
        problems(&json(&out)),
        [("acme/known".to_string(), "app/a.scss".to_string(), 2, 40)]
    );
    assert!(dir.path().join(".duxit/cache/index.json").is_file());
    // A changed import is read again, not taken from the cache.
    write(
        dir.path(),
        "libs/theme/_tokens.scss",
        ":root { --op-a: 1rem; --op-b: 2rem; }\n",
    );
    let out = duxit(dir.path(), &["check"]);
    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
}

#[test]
fn fix_keeps_css_math_and_sass_arithmetic_valid() {
    let scss = ".a { width: calc(100% - 0px); margin: max(0px, 1vw); --gap: 0px; }\n\
                .b { width: $gap + 8px; height: math.div(8px, 2); }\n\
                html { font-size: 10px; }\n";
    let dir = pack_project(
        &[("a.scss", scss)],
        r#"{"plugins": ["@duxit/no-px", "@duxit/standard-rules", "@duxit/angular"], "rules": {"duxit/no-px": {"base": 10}}}"#,
    );
    let out = duxit(dir.path(), &["check", "--fix"]);
    assert_eq!(stderr(&out), "duxit: fixed 3 problems in 1 file.\n");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.scss")).unwrap(),
        ".a { width: calc(100% - 0rem); margin: max(0rem, 1vw); --gap: 0rem; }\n\
         .b { width: $gap + 8px; height: math.div(8px, 2); }\n\
         html { font-size: 10px; }\n"
    );
    // Not fixed, still reported.
    let left: Vec<_> = problems(&json(&duxit(dir.path(), &["check", "--format", "json"])))
        .into_iter()
        .map(|p| (p.2, p.3))
        .collect();
    assert_eq!(left, [(2, 20), (2, 42), (3, 19)]);
}

#[test]
fn overlapping_patterns_report_an_element_once() {
    let rule = RULE.replace(
        "template.element: input[type=checkbox], input[type=radio]",
        "template.element: input\ntemplate.element: *[disabled]",
    );
    let dir = project(&[("a.html", "<input disabled>\n")]);
    write(dir.path(), ".duxit/rules/no-native-checkbox.md", &rule);
    let out = duxit(dir.path(), &["check", "--format", "json"]);
    assert_eq!(
        problems(&json(&out)),
        [(ID.to_string(), "a.html".to_string(), 1, 1)]
    );
}

#[test]
fn bad_glob_options_are_errors() {
    let dir = pack_project(
        &[("a.html", "<h1 i18n=\"@@x\">x</h1>\n")],
        r#"{"plugins": ["@duxit/standard-rules", "@duxit/angular"],
            "rules": {"duxit/i18n-id-exists": {"files": ["locale/[en.xlf"]}}}"#,
    );
    let out = duxit(dir.path(), &["check"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out)
            .contains("rule `duxit/i18n-id-exists` option `files`: bad glob `locale/[en.xlf`"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn i18n_ids_are_checked_against_the_nearest_project_translations() {
    let xlf = |id: &str| {
        format!(
            "<xliff><file><body><trans-unit id=\"{id}\"><source>x</source></trans-unit></body></file></xliff>\n"
        )
    };
    let dir = pack_project(
        &[
            ("apps/a/src/locale/messages.xlf", &xlf("a.title")),
            ("apps/a/src/locale/messages.da.xlf", &xlf("other")),
            ("apps/b/src/locale/messages.xlf", &xlf("b.title")),
            ("apps/a/src/app/x.html", "<h1 i18n=\"@@a.title\">x</h1>\n"),
            ("apps/b/src/app/y.html", "<h1 i18n=\"@@b.title\">y</h1>\n"),
        ],
        r#"{"mode": "strict", "plugins": ["@duxit/standard-rules", "@duxit/angular"]}"#,
    );
    let out = duxit(dir.path(), &["check", "--format", "json", "--cap", "0"]);
    let v = json(&out);
    let ps = v["problems"].as_array().unwrap();
    // Only app a's Danish file lacks its id; app b's file is never compared with app a.
    assert_eq!(ps.len(), 1, "{v}");
    assert_eq!(ps[0]["path"], "apps/a/src/app/x.html");
    assert_eq!(
        ps[0]["message"],
        "`@@a.title` is missing in apps/a/src/locale/messages.da.xlf"
    );
}

#[test]
fn top_level_ignore_skips_files_for_every_rule() {
    let dir = project(&[
        (
            "apps/website/index.html",
            "---\ntitle: x\n---\n<input type=\"checkbox\">\n",
        ),
        ("apps/app/a.html", "<input type=\"checkbox\">\n"),
    ]);
    write(
        dir.path(),
        "duxit.json",
        r#"{"mode": "strict", "ignore": ["apps/website/**"]}"#,
    );
    for args in [
        &["check", "--format", "json"][..],
        &["check", "--format", "json", "apps"],
    ] {
        let out = duxit(dir.path(), args);
        assert_eq!(
            problems(&json(&out)),
            [(ID.to_string(), "apps/app/a.html".to_string(), 1, 1)],
            "{args:?}"
        );
    }
}

#[test]
fn unmatched_source_options_skip_only_applicable_rules() {
    let token_rule = |sources: &str| {
        format!(
            "---\nid: opticaal/known-op-token\nseverity: error\nfiles: \"**/*.scss\"\noptions:\n  prefix: \"--op-\"\n  sources: [{sources}]\n---\nTokens.\n\n```check\nbuiltin: custom-property-defined\n```\n"
        )
    };
    let dir = pack_project(
        &[
            (".gitignore", "dist/\n"),
            ("tokens/dist/tokens.css", ":root { --op-a: 1px; }\n"),
            ("a.scss", "a { color: var(--op-a); }\n"),
        ],
        r#"{"plugins": ["@duxit/standard-rules", "@duxit/angular"]}"#,
    );
    // A typo, and a `**` search that skips the git-ignored dist folder.
    for sources in ["\"tokenz/**/*.css\"", "\"**/tokens.css\""] {
        write(dir.path(), ".duxit/rules/t.md", &token_rule(sources));
        let out = duxit(dir.path(), &["check"]);
        assert!(!stderr(&out).contains("matches no files"));
        let report = stdout(&out);
        assert!(report.contains("duxit/missing-input"), "{report}");
        assert!(!report.contains("Run `"));
        assert!(!report.contains("is not defined"));
    }
    // Naming the folder finds the file; the built-in `**/*.xlf` default is never noted.
    write(
        dir.path(),
        ".duxit/rules/t.md",
        &token_rule("\"tokens/dist/*.css\""),
    );
    let out = duxit(dir.path(), &["check"]);
    assert!(
        !stderr(&out).contains("matches no files"),
        "{}",
        stderr(&out)
    );
    assert!(stdout(&out).contains("No problems"), "{}", stdout(&out));
}

#[test]
fn js_rules_use_utf16_offsets_messages_and_rule_errors() {
    let rule = |id: &str, extra: &str, body: &str| {
        format!(
            "---\nid: {id}\nseverity: error\n{extra}---\nWhy.\n\n```check\njs: check\n```\n\n\
             ```js rule\nfunction check(file, report) {{\n{body}\n}}\n```\n\n\
             ```fail\n<marquee>x</marquee>\n```\n\n```pass\n<p>x</p>\n```\n"
        )
    };
    let marquee = rule(
        "acme/marquee",
        "message: from the rule file\n",
        "for (const el of file.elements) if (el.name === 'marquee') {\n\
         report(el);\n\
         const i = file.source.indexOf('<marquee');\n\
         report({start: i, end: i + 8}, 'from report');\n}",
    );
    let broken = rule(
        "acme/broken",
        "",
        "if (file.elements.length) throw new Error('boom');",
    );
    let dir = pack_project(
        &[
            // Non-ASCII before the element: UTF-16 and byte offsets differ.
            ("a.html", "<p>é😀</p><marquee>x</marquee>\n"),
            (".duxit/rules/marquee.md", &marquee),
            (".duxit/rules/broken.md", &broken),
            (
                "node_modules/@acme/rules/package.json",
                r#"{"name": "@acme/rules"}"#,
            ),
            ("node_modules/@acme/rules/rules/bad.md", "no front matter\n"),
            (
                "node_modules/@acme/rules/rules/good.md",
                &rule(
                    "acme/good",
                    "",
                    "for (const el of file.elements) if (el.name === 'marquee') report(el, 'x');",
                ),
            ),
        ],
        r#"{"plugins": []}"#,
    );
    let out = duxit(dir.path(), &["check", "--format", "json"]);
    let v = json(&out);
    let found: Vec<(String, u64, String)> = v["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["rule"].as_str().unwrap().to_string(),
                p["column"].as_u64().unwrap(),
                p["message"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    let marquee: Vec<_> = found.iter().filter(|p| p.0 == "acme/marquee").collect();
    assert_eq!(marquee.len(), 2, "{found:?}");
    // The element and the indexOf offset land on the same column.
    assert_eq!(marquee[0].1, marquee[1].1, "{found:?}");
    let messages: Vec<_> = marquee.iter().map(|p| p.2.as_str()).collect();
    assert!(messages.contains(&"from the rule file"), "{found:?}");
    assert!(messages.contains(&"from report"), "{found:?}");
    assert!(
        found
            .iter()
            .any(|p| p.0 == "duxit/rule-error" && p.2.contains("rule `acme/broken` failed: boom")),
        "{found:?}"
    );

    // A broken rule fails its fixtures; a broken plugin rule does not hide the others.
    write(dir.path(), "duxit.json", r#"{"plugins": ["@acme/rules"]}"#);
    let out = duxit(dir.path(), &["test-rules"]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(1), "{text}{}", stderr(&out));
    assert!(text.contains("ok    acme/good"), "{text}");
    assert!(text.contains("ok    acme/marquee"), "{text}");
    assert!(text.contains("rule `acme/broken` failed: boom"), "{text}");
    assert!(text.contains("bad.md"), "{text}");
}

/// The facts, reporting and fixes in docs/rule-api.md, checked against the engine.
#[test]
fn js_rule_api_contract() {
    let rule = |id: &str, front: &str, body: &str| {
        format!(
            "---\nid: {id}\nseverity: warning\n{front}---\nWhy.\n\n```check\njs: check\n```\n\n\
             ```js rule\nfunction check(file, report) {{\n{body}\n}}\n```\n"
        )
    };
    // One summary problem per file; the second report on the same range is dropped.
    let facts = rule(
        "acme/facts",
        "files: [\"**/*\"]\n",
        "const at = (n) => file.source.slice(n.start, n.end);\n\
         report({start: 0, end: 0}, JSON.stringify({lang: file.lang, path: file.path,\n\
           els: file.elements.map((e) => [at(e), e.name, e.parent && e.parent.name, e.children.length,\n\
             e.attrs.map((a) => [a.name, a.value, at(a)])]),\n\
           imports: file.imports.map((i) => [i.source, at(i)]),\n\
           calls: file.calls.map((c) => [c.name, c.member, c.constructor, c.args, at(c)]),\n\
           keys: Object.keys(file).sort(), sandbox: [typeof console, typeof require]}));\n\
         report({start: 0, end: 0}, 'dropped');",
    );
    let first = "const i = file.source.indexOf('old'); if (i >= 0) report({start: i, end: i + 3}, 'x', 'new');";
    let dir = pack_project(
        &[
            (".duxit/rules/facts.md", &facts),
            // No `files:`: html and ts only.
            (
                ".duxit/rules/default.md",
                &rule("acme/default", "", "report({start: 0, end: 0});"),
            ),
            (
                ".duxit/rules/safe.md",
                &rule("acme/safe", "files: \"s/**\"\nfix: safe\n", first),
            ),
            (
                ".duxit/rules/none.md",
                &rule("acme/none", "files: \"n/**\"\n", first),
            ),
            (
                ".duxit/rules/outside.md",
                &rule(
                    "acme/outside",
                    "files: \"o/**\"\n",
                    "report({start: 0, end: 0}); report({start: 0, end: 1e6});",
                ),
            ),
            (
                "a.html",
                "<DIV class=\"x\" hidden (click)=\"go()\"><span>{{ a }}</span></DIV>\n",
            ),
            (
                "b.ts",
                "import { X } from './x';\n\
                 @Component({ selector: 'a', template: `<b [x]=\"y\">z</b>` })\n\
                 export class A { f() { new Foo('a', b); this.http.get('/u'); } }\n",
            ),
            (
                "c.jsx",
                "import React from 'react';\nexport const C = () => <div onClick={go} disabled><p>{t('k')}</p></div>;\n",
            ),
            (
                "d.vue",
                "<template><div @click=\"go\" :x=\"y\"></div></template>\n<script setup>\nimport { ref } from 'vue';\nref(1);\n</script>\n",
            ),
            (
                "e.svelte",
                "<script>\nfetch('/a');\n</script>\n<button on:click={go} class:on={x}>hi</button>\n",
            ),
            (
                "h.jsx",
                "const H = <p a={\"lit\"} b={`t`} c={1} d={x} />;\nf('s', `tpl`, `a${b}`);\n",
            ),
            ("f.scss", ".a { color: red; }\n"),
            ("g.js", "const x = require(\"y\");\n"),
            ("s/a.html", "<p>old</p>\n"),
            ("n/a.html", "<p>old</p>\n"),
            ("o/a.html", "<p>old</p>\n"),
        ],
        "{}",
    );
    let out = duxit(
        dir.path(),
        &["check", "--fix", "--format", "json", "--cap", "0"],
    );
    assert!(
        stdout(&out).starts_with('{'),
        "{}{}",
        stdout(&out),
        stderr(&out)
    );
    let v = json(&out);
    let all = v["problems"].as_array().unwrap();
    let by = |rule: &str| -> Vec<&serde_json::Value> {
        all.iter().filter(|p| p["rule"] == rule).collect()
    };
    let facts: std::collections::BTreeMap<String, serde_json::Value> = by("acme/facts")
        .into_iter()
        .map(|p| {
            (
                p["path"].as_str().unwrap().into(),
                serde_json::from_str(p["message"].as_str().unwrap()).unwrap(),
            )
        })
        .collect();
    let f = |path: &str| &facts[path];
    use serde_json::json as j;
    assert_eq!(f("a.html")["lang"], "html");
    assert_eq!(
        f("a.html")["keys"],
        j!([
            "calls", "elements", "imports", "lang", "options", "path", "source"
        ])
    );
    assert_eq!(f("a.html")["sandbox"], j!(["undefined", "undefined"]));
    assert_eq!(
        f("a.html")["els"],
        j!([
            [
                "<DIV class=\"x\" hidden (click)=\"go()\">",
                "DIV",
                null,
                1,
                [
                    ["class", "x", "class=\"x\""],
                    ["hidden", null, "hidden"],
                    ["(click)", "go()", "(click)=\"go()\""]
                ]
            ],
            ["<span>", "span", "DIV", 0, []]
        ])
    );
    assert_eq!(f("a.html")["imports"], j!([]));
    // Inline templates and calls; an import covers the quoted module name.
    assert_eq!(
        f("b.ts")["els"],
        j!([["<b [x]=\"y\">", "b", null, 0, [["[x]", "y", "[x]=\"y\""]]]])
    );
    assert_eq!(f("b.ts")["imports"], j!([["./x", "'./x'"]]));
    let calls = &f("b.ts")["calls"];
    assert_eq!(
        calls[1],
        j!(["Foo", false, true, ["a", null], "new Foo('a', b)"])
    );
    assert_eq!(
        calls[2],
        j!(["get", true, false, ["/u"], "this.http.get('/u')"])
    );
    // Expressions in braces have no value.
    assert_eq!(
        f("c.jsx")["els"][0][4],
        j!([
            ["onClick", null, "onClick={go}"],
            ["disabled", null, "disabled"]
        ])
    );
    assert_eq!(
        f("c.jsx")["calls"],
        j!([["t", false, false, ["k"], "t('k')"]])
    );
    assert_eq!(
        f("d.vue")["els"][0][4],
        j!([["@click", "go", "@click=\"go\""], [":x", "y", ":x=\"y\""]])
    );
    assert_eq!(f("d.vue")["imports"], j!([["vue", "'vue'"]]));
    assert_eq!(
        f("e.svelte")["els"][0][4][0],
        j!(["on:click", null, "on:click={go}"])
    );
    assert_eq!(f("e.svelte")["calls"][0][0], "fetch");
    // Literals have a value, also in braces or without `${}`.
    let values: Vec<_> = f("h.jsx")["els"][0][4]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a[1].clone())
        .collect();
    assert_eq!(j!(values), j!(["lit", "t", "1", null]));
    assert_eq!(f("h.jsx")["calls"][0][3], j!(["s", "tpl", null]));
    assert_eq!(f("f.scss")["els"], j!([]));
    assert_eq!(f("f.scss")["calls"], j!([]));
    assert_eq!(f("g.js")["imports"], j!([["y", "\"y\""]]));
    assert!(all.iter().all(|p| p["message"] != "dropped"), "{all:?}");

    let paths = |rule| {
        by(rule)
            .iter()
            .map(|p| p["path"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        paths("acme/default"),
        ["a.html", "b.ts", "n/a.html", "o/a.html", "s/a.html"]
    );
    assert_eq!(by("acme/default")[0]["message"], "`acme/default`");
    // `fix: safe` applies; no `fix:` discards the replacement.
    assert_eq!(
        std::fs::read_to_string(dir.path().join("s/a.html")).unwrap(),
        "<p>new</p>\n"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("n/a.html")).unwrap(),
        "<p>old</p>\n"
    );
    assert!(
        by("acme/none")[0].get("fix").is_none() && by("acme/none")[0].get("suggestion").is_none()
    );
    // A report outside the file drops the rule's other reports for it.
    assert!(by("acme/outside").is_empty(), "{all:?}");
    let error: Vec<_> = by("duxit/rule-error");
    assert_eq!(error.len(), 1, "{all:?}");
    assert_eq!(error[0]["path"], "o/a.html");
    assert!(
        error[0]["message"]
            .as_str()
            .unwrap()
            .contains("outside the file"),
        "{all:?}"
    );
}

#[test]
fn text_paths_are_relative_to_the_current_folder() {
    let dir = pack_project(
        &[
            ("apps/web/a.scss", ".a { padding: 24px; }\n"),
            ("libs/ui/b.scss", ".b { margin: 8px; }\n"),
        ],
        r#"{"plugins": ["@duxit/no-px", "@duxit/standard-rules", "@duxit/angular"]}"#,
    );
    // Run in a subfolder: paths open on click from there.
    let out = duxit(&dir.path().join("apps/web"), &["check", "../.."]);
    let text = stdout(&out);
    assert!(
        text.contains("\na.scss:1:15  ") || text.starts_with("a.scss:1:15  "),
        "{text}"
    );
    assert!(text.contains("../../libs/ui/b.scss:1:14  "), "{text}");
    // Not a terminal: no hyperlink codes.
    assert!(!text.contains('\x1b'), "{text}");
    // JSON keeps paths from the project root.
    let out = duxit(
        &dir.path().join("apps/web"),
        &["check", "../..", "--format", "json"],
    );
    let paths: Vec<_> = problems(&json(&out)).into_iter().map(|p| p.1).collect();
    assert_eq!(paths, ["apps/web/a.scss", "libs/ui/b.scss"]);
}

#[test]
fn github_format_annotates_from_the_repository_root() {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path().join("frontend");
    std::fs::create_dir_all(&root).unwrap();
    write(
        &root,
        "duxit.json",
        r#"{"plugins": ["@duxit/no-px", "@duxit/standard-rules", "@duxit/angular"], "mode": "strict"}"#,
    );
    write(&root, "src/a.scss", ".a {\n  padding: 24px;\n}\n");
    let out = Command::new(env!("CARGO_BIN_EXE_duxit"))
        .env_remove("GITHUB_BASE_REF")
        .args(["check", "--format", "github"])
        .current_dir(&root)
        .env("GITHUB_WORKSPACE", repo.path())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let text = stdout(&out);
    assert!(
        text.starts_with(
            "::error file=frontend/src/a.scss,line=2,col=12,endLine=2,endColumn=16,title=duxit/no-px::"
        ),
        "{text}"
    );
    assert!(
        text.ends_with("Mode strict, phase ci: 1 blocking.\n"),
        "{text}"
    );
}

/// Copy `from` to `to`, with every line break in text files as CRLF.
fn copy_crlf(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let dest = to.join(p.file_name().unwrap());
        if p.is_dir() {
            copy_crlf(&p, &dest);
        } else {
            let bytes = std::fs::read(&p).unwrap();
            match String::from_utf8(bytes.clone()) {
                Ok(t) => std::fs::write(&dest, t.replace("\r\n", "\n").replace('\n', "\r\n")),
                Err(_) => std::fs::write(&dest, bytes),
            }
            .unwrap();
        }
    }
}

#[test]
fn crlf_files_give_the_same_problems() {
    // Windows editors and git often write CRLF.
    let dir = tempfile::tempdir().unwrap();
    copy_crlf(&corpus(), dir.path());
    let args = ["check", "--cap", "0", "--format", "json"];
    let lf = problems(&json(&duxit(&corpus(), &args)));
    let crlf = problems(&json(&duxit(dir.path(), &args)));
    assert!(!lf.is_empty());
    assert_eq!(crlf, lf);
    let out = duxit(dir.path(), &["test-rules"]);
    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
}

#[test]
fn javascript_modules_scripts_and_commonjs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("duxit.json"), r#"{"plugins":["@duxit/standard-rules", "@duxit/angular"],"rules":{"duxit/no-restricted-import":{"paths":["legacy"]}}}"#).unwrap();
    for (name, src) in [
        ("a.js", "const format = names =>\n  names.join(', ');"),
        // The same call in tests is not flagged.
        ("a.spec.js", "expect(names.join(', ')).toBe('a, b');"),
        ("a.test.ts", "expect(names.join(', ')).toBe('a, b');"),
        ("b.mjs", "export { format } from 'legacy/format';"),
        ("c.cjs", "module.exports = require('legacy');"),
        (
            "clean.js",
            "import('allowed'); items.join(','); loader.require('legacy'); require(path);",
        ),
    ] {
        std::fs::write(root.join(name), src).unwrap();
    }
    let out = duxit(root, &["check", "--format", "json"]);
    let found = problems(&json(&out));
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(found.contains(&("duxit/no-join-comma".into(), "a.js".into(), 2, 3)));
    for name in ["b.mjs", "c.cjs"] {
        assert!(
            found
                .iter()
                .any(|(rule, path, _, _)| rule == "duxit/no-restricted-import" && path == name)
        );
    }
    std::fs::write(root.join("bad.js"), "const count: number = 1;").unwrap();
    let out = duxit(root, &["check", "bad.js"]);
    assert!(
        stdout(&out).contains("JavaScript syntax error"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn javascript_checks_jsx_and_respects_bundle_ignores() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(
        root.join("duxit.json"),
        r#"{
        "plugins": ["@duxit/standard-rules", "@duxit/angular"],
        "ignore": ["vendor/**"]
    }"#,
    )
    .unwrap();
    std::fs::create_dir(root.join("vendor")).unwrap();
    for file in [
        "chart.min.js",
        "chart.min.mjs",
        "chart.min.cjs",
        "vendor/chart.js",
    ] {
        std::fs::write(root.join(file), "names.join(', ');").unwrap();
    }
    std::fs::write(
        root.join("App.js"),
        r#"export default () => <div>{names.join(", ")}</div>;"#,
    )
    .unwrap();
    let out = duxit(root, &["check", "--format", "json"]);
    let report = json(&out);
    assert_eq!(report["summary"]["files"], 1);
    assert_eq!(
        problems(&report),
        [("duxit/no-join-comma".into(), "App.js".into(), 1, 28)]
    );
    // A minified file is checked only if it is named.
    let out = duxit(root, &["check", "chart.min.js", "--format", "json"]);
    assert_eq!(json(&out)["summary"]["problems"], 1);
}

#[test]
fn react_template_and_script_rules() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".duxit/rules")).unwrap();
    std::fs::write(
        root.join("duxit.json"),
        r#"{"plugins":["@duxit/standard-rules", "@duxit/angular"]}"#,
    )
    .unwrap();
    std::fs::write(
        root.join(".duxit/rules/native.md"),
        r#"---
id: demo/native
severity: error
---
Use the shared control.
```check
template.element: input[type=checkbox], input[type=radio]
```

```fail jsx
const node = <input type="checkbox" />;
```

```pass tsx
const node = <Input type="checkbox" />;
```
"#,
    )
    .unwrap();
    for file in ["Controls.jsx", "List.tsx"] {
        std::fs::copy(
            corpus().parent().unwrap().join("react").join(file),
            root.join(file),
        )
        .unwrap();
    }
    let out = duxit(root, &["test-rules"]);
    assert!(out.status.success(), "{} {}", stdout(&out), stderr(&out));
    let out = duxit(root, &["check", "--format", "json"]);
    let mut hits = problems(&json(&out));
    hits.sort();
    assert_eq!(
        hits,
        [
            ("demo/native".into(), "Controls.jsx".into(), 7, 5),
            ("demo/native".into(), "List.tsx".into(), 4, 24),
            ("duxit/no-join-comma".into(), "List.tsx".into(), 3, 31),
        ]
    );
}

#[test]
fn jsx_defaults_and_wrapped_ignores() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".duxit/rules")).unwrap();
    std::fs::write(root.join("duxit.json"), "{}").unwrap();
    for (name, pattern) in [
        ("native", "template.element: input[type=checkbox]"),
        ("menu", "builtin: menu-keys"),
        ("exact", "template.element: Button[type=primary]"),
        ("fold", "template.element: Button[type=primary i]"),
    ] {
        std::fs::write(
            root.join(format!(".duxit/rules/{name}.md")),
            format!("---\nid: demo/{name}\nseverity: error\n---\nTest\n```check\n{pattern}\n```\n"),
        )
        .unwrap();
    }
    for ext in ["js", "mjs", "cjs", "jsx", "tsx"] {
        let path = format!("App.{ext}");
        std::fs::write(
            root.join(&path),
            r#"const app = <>
  {/* duxit-ignore demo/native: legacy */}
  {/* another comment */}
  <input type="checkbox" />
  <input type="CHECKBOX" />
  <ul role="menu" onKeyDown={handle} />
  <Button type="PRIMARY" />
</>;"#,
        )
        .unwrap();
        let out = duxit(root, &["check", &path, "--format", "json"]);
        let report = json(&out);
        let mut hits = problems(&report);
        hits.sort();
        assert_eq!(
            hits,
            [
                ("demo/fold".into(), path.clone(), 7, 3),
                ("demo/native".into(), path, 5, 3)
            ]
        );
        assert_eq!(report["summary"]["suppressed"], 1);
    }
}

#[test]
fn vue_diagnostics_and_fixes_use_original_ranges() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".duxit/rules")).unwrap();
    std::fs::write(
        root.join("duxit.json"),
        r#"{
        "plugins":["@duxit/no-px", "@duxit/standard-rules", "@duxit/angular"], "cap": 20,
        "rules":{"duxit/no-restricted-import":{"paths":["legacy"]}}
    }"#,
    )
    .unwrap();
    std::fs::write(
        root.join(".duxit/rules/vue.md"),
        r#"---
id: demo/vue
severity: error
---
Check Vue bindings and event handlers.
```check
template.element: input[:checked][@change], section[v-if]
ts.call: legacy()
```

```fail vue
<template><input :checked="ready" @change="update" /></template>
```

```pass vue
<template><input checked /></template>
```
"#,
    )
    .unwrap();
    let path = root.join("Picker.vue");
    let src = include_str!("../../../tests/vue/Picker.vue");
    std::fs::write(&path, src).unwrap();
    let out = duxit(root, &["test-rules"]);
    assert!(out.status.success(), "{} {}", stdout(&out), stderr(&out));
    let out = duxit(root, &["check", "--format", "json"]);
    let mut hits = problems(&json(&out));
    hits.sort();
    let expected = [
        ("demo/vue", "<section"),
        ("demo/vue", "<input"),
        ("demo/vue", "legacy()"),
        ("duxit/no-join-comma", "names.join"),
        ("duxit/no-px", "16px"),
        ("duxit/no-px", "8px"),
        ("duxit/no-restricted-import", "\"legacy/ui\""),
    ]
    .map(|(rule, needle)| {
        let (line, col) = src
            .lines()
            .enumerate()
            .find_map(|(i, l)| l.find(needle).map(|p| (i + 1, p + 1)))
            .unwrap();
        (
            rule.to_owned(),
            "Picker.vue".to_owned(),
            line as u64,
            col as u64,
        )
    });
    assert_eq!(hits, expected);
    let out = duxit(root, &["check", "--fix"]);
    assert!(out.status.success(), "{} {}", stdout(&out), stderr(&out));
    let fixed = std::fs::read_to_string(path).unwrap();
    // A Sass variable can participate in arithmetic. Only the CSS declaration is safe.
    assert_eq!(fixed, src.replace("8px", "0.5rem"));
}

#[test]
fn vue_binding_calls_and_component_aliases() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".duxit/rules")).unwrap();
    std::fs::write(
        root.join("duxit.json"),
        r#"{"plugins":["@duxit/standard-rules", "@duxit/angular"],"cap":30}"#,
    )
    .unwrap();
    std::fs::write(
        root.join(".duxit/rules/bindings.md"),
        r#"---
id: demo/bindings
severity: error
---
Check bindings.
```check
template.element: ui-checkbox[:model-value]
ts.call: isOn()
ts.call: buildClasses()
ts.call: getPropName()
ts.call: getEvent()
ts.call: first()
ts.call: second()
ts.call: ignored()
ts.call: legacy()
```
"#,
    )
    .unwrap();
    let src = include_str!("../../../tests/vue/Bindings.vue");
    std::fs::write(root.join("Bindings.vue"), src).unwrap();
    let out = duxit(root, &["check", "--format", "json"]);
    let mut found = problems(&json(&out));
    found.sort();
    let names = [
        "<UiCheckbox",
        "isOn()",
        "buildClasses()",
        "getPropName()",
        "getEvent()",
        "first()",
        "second()",
        "names.join",
    ];
    let expected = names.map(|name| {
        let rule = if name == "names.join" {
            "duxit/no-join-comma"
        } else {
            "demo/bindings"
        };
        let (line, col) = src
            .lines()
            .enumerate()
            .find_map(|(i, l)| l.find(name).map(|p| (i + 1, p + 1)))
            .unwrap();
        (
            rule.to_owned(),
            "Bindings.vue".to_owned(),
            line as u64,
            col as u64,
        )
    });
    assert_eq!(found, expected, "{}", stdout(&out));
}

#[test]
fn svelte_checks_script_blocks_markup_and_styles() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".duxit/rules")).unwrap();
    std::fs::write(
        root.join("duxit.json"),
        r#"{
        "plugins":["@duxit/no-px", "@duxit/standard-rules", "@duxit/angular"], "cap": 20,
        "rules":{"duxit/no-restricted-import":{"paths":["legacy"]}}
    }"#,
    )
    .unwrap();
    std::fs::write(
        root.join(".duxit/rules/svelte.md"),
        r#"---
id: demo/svelte
severity: error
---
Check nested markup and block expressions.
```check
template.element: input[type=checkbox][on:change], Label[name][class:active]
ts.call: ready()
ts.call: visible(*)
ts.call: legacy(*)
ts.call: fetchData()
```

```fail svelte
{#if ready()}<div />{/if}
```

```pass svelte
<p>ready()</p>
```
"#,
    )
    .unwrap();
    let src = include_str!("../../../tests/svelte/Picker.svelte");
    let path = root.join("Picker.svelte");
    std::fs::write(&path, src).unwrap();
    let out = duxit(root, &["test-rules"]);
    assert!(out.status.success(), "{} {}", stdout(&out), stderr(&out));
    let out = duxit(root, &["check", "--format", "json"]);
    let mut hits = problems(&json(&out));
    hits.sort();
    let expected = [
        ("demo/svelte", "ready()"),
        ("demo/svelte", "visible(names)"),
        ("demo/svelte", "<input"),
        ("demo/svelte", "legacy(name)"),
        ("demo/svelte", "<Label"),
        ("demo/svelte", "fetchData()"),
        ("duxit/no-join-comma", "names.join"),
        ("duxit/no-px", "8px"),
        ("duxit/no-restricted-import", "\"legacy/ui\""),
    ]
    .map(|(rule, needle)| {
        let (line, col) = src
            .lines()
            .enumerate()
            .find_map(|(i, l)| l.find(needle).map(|p| (i + 1, p + 1)))
            .unwrap();
        (
            rule.to_owned(),
            "Picker.svelte".to_owned(),
            line as u64,
            col as u64,
        )
    });
    assert_eq!(hits, expected, "{}", stdout(&out));
    let out = duxit(root, &["check", "--fix"]);
    assert!(out.status.success(), "{}", stdout(&out));
    assert_eq!(
        std::fs::read_to_string(path).unwrap(),
        src.replace("8px", "0.5rem")
    );
}

#[test]
fn pretty_report_groups_files_and_keeps_full_totals() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("duxit.json"),r#"{"mode":"strict","plugins":["@duxit/no-px", "@duxit/standard-rules", "@duxit/angular"],"rules":{"duxit/no-join-comma":{"severity":"warning"}}}"#).unwrap();
    std::fs::write(
        root.join("booking.scss"),
        ".a { padding: 8px; }\n.b { margin: 4px; }",
    )
    .unwrap();
    std::fs::write(root.join("list.ts"), "names.join(', ');").unwrap();
    let out = duxit(root, &["check", "--format", "pretty", "--cap", "2"]);
    assert_eq!(out.status.code(), Some(1));
    let report = stdout(&out);
    assert!(!report.contains('\x1b'));
    assert_eq!(report.matches("booking.scss").count(), 1);
    for expected in [
        "1:15",
        "2:14",
        "ERROR",
        "duxit/no-px",
        "Showing 2 of 3",
        "Most frequent rules",
        "duxit/no-join-comma",
        "BLOCKED",
        "2 errors",
        "1 warning",
        "2 files checked",
        "2 safe fixes",
        "Rerun the same check with --fix",
    ] {
        assert!(report.contains(expected), "{expected} missing in {report}");
    }
    let out = duxit(
        root,
        &[
            "check", "--format", "pretty", "--cap", "0", "--phase", "edit",
        ],
    );
    let report = stdout(&out);
    assert!(out.status.success());
    assert!(
        report.contains("non-blocking") && report.contains("WARN ") && report.contains("list.ts"),
        "{report}"
    );
    assert!(!report.contains("Showing"));
}

/// util-linux's script(1) gives the real CLI a terminal even on CI.
#[cfg(target_os = "linux")]
#[test]
fn interactive_report_respects_editor_and_agent_context() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(
        root.join("duxit.json"),
        r#"{"plugins":["@duxit/no-px", "@duxit/standard-rules", "@duxit/angular"]}"#,
    )
    .unwrap();
    let src = ".a { /* 😀 */ padding: 8px; }";
    std::fs::write(root.join("a.scss"), src).unwrap();
    let run = |args: &str, env: &[(&str, &str)]| {
        let mut cmd = Command::new("script");
        for key in [
            "CI",
            "CODEX_CI",
            "CODEX_THREAD_ID",
            "CLAUDECODE",
            "CURSOR_AGENT",
            "GITHUB_ACTIONS",
            "NO_COLOR",
            "DUXIT_EDITOR",
            "SSH_CONNECTION",
            "SSH_TTY",
            "WSL_DISTRO_NAME",
            "REMOTE_CONTAINERS",
            "REMOTE_CONTAINERS_IPC",
            "VSCODE_REMOTE_NAME",
            "VSCODE_IPC_HOOK_CLI",
            "CURSOR_TRACE_ID",
            "TERMINAL_EMULATOR",
        ] {
            cmd.env_remove(key);
        }
        let out = cmd
            .current_dir(root)
            .env("DUXIT_BIN", env!("CARGO_BIN_EXE_duxit"))
            .env("TERM", "xterm-256color")
            .env("TERM_PROGRAM", "vscode")
            .envs(env.iter().copied())
            .args([
                "-qec",
                &format!(r#""$DUXIT_BIN" check {args}"#),
                "/dev/null",
            ])
            .output()
            .unwrap();
        assert!(out.status.success(), "{} {}", stdout(&out), stderr(&out));
        stdout(&out)
    };
    let report = run("", &[]);
    let prefix = &src[..src.find("8px").unwrap()];
    assert!(report.contains("vscode://file"));
    let jetbrains = ("TERMINAL_EMULATOR", "JetBrains-JediTerm");
    for env in [
        &[jetbrains, ("TERM_PROGRAM", "other")][..],
        &[("DUXIT_EDITOR", "jetbrains"), ("VSCODE_IPC_HOOK_CLI", "1")],
    ] {
        let report = run("", env);
        assert!(report.contains("a.scss:1\x1b"), "{report}");
        assert!(!report.contains("vscode://file"));
    }
    // VS Code started from a JetBrains terminal inherits its variable.
    assert!(run("", &[jetbrains]).contains("vscode://file"));
    assert!(
        report.contains(&format!("a.scss:1:{}", prefix.encode_utf16().count() + 1)),
        "{report}"
    );
    assert!(report.contains(&format!("1:{}", prefix.chars().count() + 1)));
    assert!(report.contains("Rerun the same check with --fix"));
    for key in [
        "SSH_CONNECTION",
        "WSL_DISTRO_NAME",
        "REMOTE_CONTAINERS",
        "VSCODE_IPC_HOOK_CLI",
    ] {
        assert!(!run("", &[(key, "1")]).contains("vscode://file"));
    }
    assert!(
        run(
            "",
            &[("VSCODE_IPC_HOOK_CLI", "1"), ("DUXIT_EDITOR", "cursor")]
        )
        .contains("cursor://file")
    );
    assert!(
        !run("", &[("SSH_CONNECTION", "1"), ("DUXIT_EDITOR", "cursor")]).contains("cursor://file")
    );
    for format in ["--format pretty", "--format text"] {
        assert!(
            !run(
                format,
                &[("DUXIT_EDITOR", "off"), ("TERM_PROGRAM", "other")]
            )
            .contains("\x1b]8;")
        );
    }
    for report in [
        run("--phase done a.scss", &[("TERM_PROGRAM", "other")]),
        run("", &[("CI", "1")]),
        run("", &[("CLAUDECODE", "1")]),
    ] {
        for part in [
            "why:",
            "see:",
            "fix: replace with",
            "rerun the same check with --fix",
        ] {
            assert!(report.contains(part), "{report}");
        }
        assert!(!report.contains('\x1b'));
    }
}

#[test]
fn discovery_skips_dependencies_without_a_gitignore() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(
        root.join("duxit.json"),
        r#"{"plugins":["@duxit/standard-rules", "@duxit/angular"]}"#,
    )
    .unwrap();
    let dep = "packages/web/node_modules/lib/index.js";
    for file in ["app.js", "node_modules/@duxit/cli/bin/duxit.js", dep] {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "names.join(', ');").unwrap();
    }
    for (arg, expected) in [
        (".", "app.js"),
        ("packages/web/node_modules", dep),
        (dep, dep),
    ] {
        let report = json(&duxit(root, &["check", arg, "--format", "json"]));
        assert_eq!(report["summary"]["files"], 1);
        assert_eq!(problems(&report)[0].1, expected);
    }

    std::fs::write(
        root.join("duxit.json"),
        r#"{"plugins":["@duxit/standard-rules", "@duxit/angular"],"includeNodeModules":true}"#,
    )
    .unwrap();
    let report = json(&duxit(root, &["check", "--format", "json"]));
    assert_eq!(report["summary"]["files"], 3);

    std::fs::write(
        root.join(".gitignore"),
        "**/node_modules/*\n!packages/web/node_modules/lib/\n",
    )
    .unwrap();
    let report = json(&duxit(root, &["check", ".", "--format", "json"]));
    assert_eq!(report["summary"]["files"], 2);
    assert!(problems(&report).iter().any(|p| p.1 == dep));
}

#[test]
fn standard_rules_are_on_for_new_projects_and_opt_in_for_existing_ones() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert!(duxit(root, &["init"]).status.success());
    write(
        root,
        "View.tsx",
        "const view = <button tabIndex={3}>Next</button>;",
    );
    write(
        root,
        "Card.vue",
        "<template><input tabindex=\"1\" /></template>",
    );
    write(
        root,
        "News.svelte",
        "<p>News</p>\n<style>p { color: light-dark(red, light-dark(black, white)); }</style>",
    );
    write(root, "page.html", "<a href=\"javascript:void(0)\">Save</a>");
    write(root, "app.css", "button { padding: 8px; }");
    let check = || json(&duxit(root, &["check", "--format", "json", "--cap", "0"]));
    let out = check();
    let hits = problems(&out);
    // `app.css` has px, but `duxit/no-px` is a plugin of its own.
    assert_eq!(hits.len(), 4, "{hits:?}");
    assert_eq!(out["summary"]["warnings"], 4);
    assert!(hits.contains(&(
        "duxit/no-positive-tabindex".into(),
        "View.tsx".into(),
        1,
        22
    )));
    assert!(hits.contains(&(
        "duxit/no-positive-tabindex".into(),
        "Card.vue".into(),
        1,
        18
    )));
    assert!(hits.contains(&(
        "duxit/no-nested-light-dark".into(),
        "News.svelte".into(),
        2,
        35
    )));
    let explanation = stdout(&duxit(root, &["explain", "duxit/no-javascript-url"]));
    assert!(explanation.contains("@duxit/standard-rules/no-javascript-url.md"));
    write(root, "duxit.json", r#"{"plugins":["@duxit/angular"]}"#);
    assert!(problems(&check()).is_empty());
    write(
        root,
        "duxit.json",
        r#"{"plugins":["@duxit/standard-rules"],"rules":{"duxit/no-positive-tabindex":{"severity":"off"}}}"#,
    );
    let standard = problems(&check());
    assert_eq!(standard.len(), 2, "{standard:?}");
    assert!(standard.iter().all(|p| matches!(
        p.0.as_str(),
        "duxit/no-javascript-url" | "duxit/no-nested-light-dark"
    )));
    write(
        root,
        "duxit.json",
        r#"{"plugins":["@duxit/no-px"],"rules":{"duxit/img-alt":"warning","duxit/no-zoom-lock":"off"}}"#,
    );
    write(
        root,
        "b.css",
        "/* duxit-ignore duxit/reduced-motion: ok */\n",
    );
    let out = duxit(root, &["check", "--format", "json"]);
    let px = problems(&json(&out));
    assert!(px.contains(&("duxit/no-px".into(), "app.css".into(), 1, 19)));
    assert!(
        stdout(&out).contains("which is not loaded; to load it, add `@duxit/standard-rules`"),
        "{}",
        stdout(&out)
    );
    // Settings of a rule that is off say which plugin has it.
    assert!(
        stderr(&out).contains("img-alt` is not loaded; its settings are ignored; to load it, add")
            && !stderr(&out).contains("no-zoom-lock"),
        "{}",
        stderr(&out)
    );
    let out = duxit(root, &["explain", "duxit/img-alt"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("add `@duxit/standard-rules` to `plugins`"));
}

#[test]
fn unslop_is_opt_in_and_respects_policy_and_scoped_styles() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let config = |s: &str| std::fs::write(root.join("duxit.json"), s).unwrap();
    let check = || duxit(root, &["check", "--format", "json", "--cap", "0"]);
    std::fs::write(
        root.join("view.tsx"),
        r#"const h = <h2 className="font-bold italic">News</h2>;"#,
    )
    .unwrap();
    std::fs::write(root.join("view.vue"),"<template><p>News</p></template>\n<style>.a { transition: all 200ms; } .b { background: linear-gradient(red, blue); } .c { background-clip: text; }</style>").unwrap();
    std::fs::write(
        root.join("view.svelte"),
        "<style>p { padding: 13px; }</style><p>News</p>",
    )
    .unwrap();
    config(r#"{"mode":"strict"}"#);
    let out = check();
    assert!(problems(&json(&out)).is_empty());
    assert!(!stderr(&out).contains("experimental"), "{}", stderr(&out));
    config(r#"{"mode":"strict","plugins":["@duxit/unslop"]}"#);
    let out = check();
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    // On stderr, so JSON output stays valid.
    assert!(
        stderr(&out).contains("duxit: note: @duxit/unslop is experimental"),
        "{}",
        stderr(&out)
    );
    let report = json(&out);
    let p = problems(&report);
    assert!(
        p.iter()
            .any(|(id, _, line, _)| id == "unslop/no-transition-all" && *line == 2),
        "{p:?}"
    );
    assert!(p.iter().any(|(id, _, _, _)| id == "unslop/no-heavy-type"));
    assert!(
        p.iter()
            .any(|(id, _, _, _)| id == "unslop/consistent-spacing")
    );
    assert!(
        !p.iter()
            .any(|(id, _, _, _)| id == "unslop/no-gradient-text")
    );
    let tested = duxit(root, &["test-rules"]);
    assert!(
        stdout(&tested).contains("All 39 rules passed"),
        "{}",
        stdout(&tested)
    );
    config(
        r#"{"mode":"strict","plugins":["@duxit/unslop"],"rules":{
        "unslop/no-heavy-type":{"options":{"maxWeight":700}},
        "unslop/no-transition-all":{"severity":"off"},
        "unslop/consistent-spacing":{"scale":[13]}
    }}"#,
    );
    let out = check();
    assert!(out.status.success(), "{} {}", stdout(&out), stderr(&out));
    let p = problems(&json(&out));
    assert_eq!(p.len(), 2, "{p:?}");
    config(
        r#"{"plugins":["@duxit/unslop"],"rules":{"unslop/consistent-spacing":{"options":{"scale":["wrong"]}}}}"#,
    );
    let out = check();
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("unslop/consistent-spacing.scale"));
}

#[test]
fn review_input_size_alongside_safe_fix() {
    let source = "input { font-size: .875rem; padding: 8px; }\n";
    let dir = pack_project(
        &[("form.css", source)],
        r#"{"plugins":["@duxit/no-px", "@duxit/standard-rules","@duxit/angular"]}"#,
    );
    let root = dir.path();
    for format in ["pretty", "text"] {
        let out = stdout(&duxit(root, &["check", "--format", format]));
        assert!(out.contains("Preview assumes a 16px root"), "{out}");
        assert!(out.contains("Review only"), "{out}");
        assert!(out.contains("- .875rem\n"), "{out}");
        assert!(out.contains("+ 1rem\n"), "{out}");
    }
    let file = root.join("form.css");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), source);
    let result = json(&duxit(root, &["check", "--fix", "--format", "json"]));
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "input { font-size: .875rem; padding: 0.5rem; }\n"
    );
    let problems = result["problems"].as_array().unwrap();
    assert_eq!(problems.len(), 1, "{result}");
    let p = &problems[0];
    assert_eq!(p["rule"], "duxit/min-input-font-size");
    assert!(p.get("fix").is_none());
    assert_eq!(p["path"], "form.css");
    assert_eq!(
        (p["line"].as_u64(), p["endLine"].as_u64()),
        (Some(1), Some(1))
    );
    assert_eq!(p["column"], 20);
    assert_eq!(p["endColumn"], 27);
    assert_eq!(
        p["suggestion"],
        serde_json::json!({"original":".875rem","replacement":"1rem"})
    );
    write(
        root,
        "form.css",
        "input { font-size: 1rem; padding: 0.5rem; }\n",
    );
    assert_eq!(
        json(&duxit(root, &["check", "--format", "json"]))["problems"],
        serde_json::json!([])
    );
}

#[test]
fn patch_rules_keep_plugin_text_out_of_automatic_fixes() {
    let rule = r#"---
id: project/review
severity: warning
fix: patch
---
Review the label.

```check
js: check
```

```js rule
function check(file, report) {
  const i = file.source.indexOf("old");
  if (i >= 0) report({start: i, end: i + 3}, "Check label", "new\n\x1b[31m");
}
```

```fail
<p>old</p>
```

```pass
<p>new</p>
```
"#;
    let original = "<p>😀 old</p>\r\n";
    let dir = pack_project(
        &[("a.html", original), (".duxit/rules/review.md", rule)],
        "{}",
    );
    let result = json(&duxit(dir.path(), &["check", "--fix", "--format", "json"]));
    let p = &result["problems"][0];
    assert_eq!(p["column"], 6);
    assert_eq!(p["suggestion"]["original"], "old");
    assert_eq!(p["suggestion"]["replacement"], "new\n\x1b[31m");
    assert!(p.get("fix").is_none());
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.html")).unwrap(),
        original
    );
    let text = stdout(&duxit(dir.path(), &["check", "--format", "text"]));
    assert!(text.contains(r"+ new\n\u{1b}[31m"), "{text}");
}

#[test]
fn custom_root_keeps_input_warning_without_a_rem_preview() {
    for (path, src) in [
        (
            "form.css",
            "html { font-size: 62.5%; } input { font-size: 14px; }",
        ),
        (
            "form.scss",
            "input { font-size: 14px; } :root { font-size: 10px; }",
        ),
        (
            "form.vue",
            "<style>html { font-size: 62.5%; }</style><style>input { font-size: 14px; }</style>",
        ),
    ] {
        let dir = pack_project(&[(path, src)], r#"{"plugins":["@duxit/standard-rules"]}"#);
        let result = json(&duxit(dir.path(), &["check", "--format", "json"]));
        let p = &result["problems"][0];
        assert_eq!(p["rule"], "duxit/min-input-font-size", "{result}");
        assert!(p.get("suggestion").is_none(), "{result}");
        assert!(p["message"].as_str().unwrap().contains("computed size"));
    }
}

#[test]
fn test_file_exists_matches_literal_stems_and_rejects_unsafe_patterns() {
    let rule = include_str!("../../../docs/examples/test-file-exists.md");
    let dir = project(&[
        (".duxit/rules/test.md", rule),
        ("packages/shop/view-model/src/A[1].ts", ""),
        ("packages/shop/test/A1Test.ts", ""),
    ]);
    let root = dir.path();
    let test = duxit(root, &["test-rules"]);
    assert!(test.status.success(), "{} {}", stdout(&test), stderr(&test));
    let check = || duxit(root, &["check", "--format", "json"]);
    assert_eq!(problems(&json(&check())).len(), 1);
    write(root, "packages/shop/test/A[1]Test.ts", "");
    assert!(problems(&json(&check())).is_empty());
    for bad in ["../{name}.ts", "tests/*.ts", "tests/[/{name}.ts"] {
        write(
            root,
            ".duxit/rules/test.md",
            &rule.replace("packages/*/test/**/{name}Test.ts", bad),
        );
        assert_eq!(check().status.code(), Some(2));
    }
}

#[test]
fn explicit_scss_imports_prefer_import_only_tokens() {
    let rule = r#"---
id: project/tokens
severity: error
files: "**/*.scss"
---
Use defined tokens.

```check
builtin: custom-property-defined
```
"#;
    let dir = pack_project(
        &[
            (".duxit/rules/tokens.md", rule),
            ("_theme.import.scss", ":root { --legacy: blue; }"),
            ("_theme.scss", ":root { --modern: red; }"),
        ],
        r#"{"mode":"strict"}"#,
    );
    for (kind, missing) in [
        ("import", "--modern"),
        ("use", "--legacy"),
        ("forward", "--legacy"),
    ] {
        write(
            dir.path(),
            "app.scss",
            &format!(
                "@{kind} './theme.scss';\n.a {{ color: var(--legacy); background: var(--modern); }}"
            ),
        );
        let result = json(&duxit(
            dir.path(),
            &["check", "app.scss", "--format", "json"],
        ));
        assert_eq!(result["summary"]["problems"], 1, "{kind}: {result}");
        assert!(
            result["problems"][0]["message"]
                .as_str()
                .unwrap()
                .contains(missing),
            "{kind}: {result}"
        );
    }
}

const TOKENS: &str = include_str!("../../../docs/examples/generated-tokens.md");
const TOKEN_RULE: &str = ".duxit/rules/tokens.md";

#[test]
fn required_inputs_follow_scope_severity_and_phase_without_running_commands() {
    let rule = TOKENS
        .replace("npm run build:tokens", "echo executed > marker")
        .replace(
            "    run: echo executed > marker",
            "    run: echo executed > marker\n  - files: [present.txt, 'generated/*.json']",
        );
    let dir = pack_project(
        &[
            (TOKEN_RULE, &rule),
            ("present.txt", ""),
            (
                "one.scss",
                "/* duxit-ignore team/known-token: existing */\n.a { color:var(--app-ink); }",
            ),
            ("two.scss", ".b { color:var(--app-bad); }"),
            ("other.xlf", ""),
        ],
        r#"{"mode":"strict"}"#,
    );
    let root = dir.path();
    let check = |phase| duxit(root, &["check", "--format", "json", "--phase", phase]);
    assert!(
        problems(&json(&duxit(
            root,
            &["check", "other.xlf", "--format", "json"]
        )))
        .is_empty()
    );
    for phase in ["edit", "done", "push", "ci"] {
        let out = check(phase);
        let report = json(&out);
        let blocks = phase != "edit";
        assert_eq!(out.status.code(), Some(i32::from(blocks)), "{report}");
        assert_eq!(
            problems(&report),
            [("duxit/missing-input".into(), TOKEN_RULE.into(), 1, 1)]
        );
        let p = &report["problems"][0];
        assert_eq!(p["blocking"], blocks);
        assert_eq!(p["severity"], "error");
        let message = p["message"].as_str().unwrap();
        assert_eq!(message.matches("dist/tokens.css").count(), 1);
        assert!(message.contains("generated/*.json") && !message.contains("present.txt"));
        assert!(message.contains("Run `echo executed > marker`"));
    }
    write(root, "duxit.json", "{}");
    for phase in ["edit", "done", "push", "ci"] {
        let out = check(phase);
        assert!(out.status.success());
        assert_eq!(json(&out)["problems"][0]["severity"], "warning");
    }
    for severity in ["warning", "off"] {
        let config = serde_json::json!({
            "mode": "strict",
            "rules": {"team/known-token": {"severity": severity}}
        });
        write(root, "duxit.json", &config.to_string());
        let out = check("ci");
        assert!(out.status.success());
        let report = json(&out);
        assert_eq!(problems(&report).len(), usize::from(severity == "warning"));
        if severity == "warning" {
            assert_eq!(report["problems"][0]["severity"], "warning");
        }
    }
    assert!(!root.join("marker").exists());
    write(root, "duxit.json", r#"{"mode":"strict"}"#);
    write(root, "dist/tokens.css", ":root { --app-ink: blue; }");
    write(root, "generated/api.json", "{}");
    let report = json(&check("ci"));
    assert_eq!(problems(&report).len(), 1, "{report}");
    assert_eq!(report["problems"][0]["rule"], "team/known-token");
    assert_eq!(report["problems"][0]["path"], "two.scss");
}

#[test]
fn missing_inputs_preserve_baselines_and_cannot_be_suppressed() {
    let dir = pack_project(
        &[
            (TOKEN_RULE, TOKENS),
            (
                "a.scss",
                "/* duxit-ignore duxit/missing-input: legacy */\n.a {color:var(--app-color)}",
            ),
        ],
        "{}",
    );
    let root = dir.path();
    let path = ".duxit/baseline.json";
    for previous in [None, Some("existing baseline")] {
        if let Some(text) = previous {
            write(root, path, text);
        }
        let out = duxit(root, &["baseline"]);
        assert_eq!(out.status.code(), Some(2));
        assert!(stderr(&out).contains("duxit/missing-input"));
        assert_eq!(
            std::fs::read_to_string(root.join(path)).ok().as_deref(),
            previous
        );
    }
}

#[test]
fn requires_validates_schema_and_fixtures() {
    let dir = pack_project(&[(TOKEN_RULE, TOKENS)], "{}");
    let root = dir.path();
    let test = || duxit(root, &["test-rules"]);
    assert!(test().status.success());
    write(
        root,
        TOKEN_RULE,
        &TOKENS.replace("file dist/tokens.css", "file elsewhere.css"),
    );
    let out = test();
    let log = format!("{}{}", stdout(&out), stderr(&out));
    assert!(
        !out.status.success() && log.contains("dist/tokens.css") && log.contains("```file"),
        "{log}"
    );
    for invalid in [
        "files: []",
        "files: foo\n    other: bad",
        "files: '../outside'",
        "files: '['",
        "command: build",
    ] {
        write(
            root,
            TOKEN_RULE,
            &TOKENS.replace("files: dist/tokens.css", invalid),
        );
        let out = duxit(root, &["check"]);
        assert_eq!(out.status.code(), Some(2), "{invalid}");
        assert!(stderr(&out).contains("requires"), "{}", stderr(&out));
    }
}

#[test]
fn translation_defaults_are_optional_but_overrides_require_a_match() {
    let dir = pack_project(
        &[("a.html", "<p i18n=\"@@hello\">Hello</p>")],
        r#"{"plugins":["@duxit/standard-rules", "@duxit/angular"]}"#,
    );
    let check = || json(&duxit(dir.path(), &["check", "--format", "json"]));
    assert!(problems(&check()).is_empty());
    write(
        dir.path(),
        "duxit.json",
        r#"{"plugins":["@duxit/standard-rules", "@duxit/angular"],"rules":{"duxit/i18n-id-exists":{"files":["locale/*.xlf","legacy/*.xlf"]}}}"#,
    );
    assert_eq!(
        problems(&check()),
        [("duxit/missing-input".into(), "duxit.json".into(), 1, 1)]
    );
    write(
        dir.path(),
        "locale/messages.xlf",
        r#"<trans-unit id="hello"/>"#,
    );
    assert!(problems(&check()).is_empty());
}

#[test]
fn missing_warning_inputs_do_not_disable_strict_syntax_errors() {
    let rule = TOKENS.replace("severity: error", "severity: warning");
    let dir = pack_project(
        &[(TOKEN_RULE, &rule), ("broken.scss", ".a { color: red;")],
        r#"{"mode":"strict","rules":{"duxit/syntax-error":{"severity":"error"}}}"#,
    );
    let out = duxit(dir.path(), &["check", "--format", "json"]);
    let report = json(&out);
    assert_eq!(out.status.code(), Some(1), "{report}");
    let ids = problems(&report)
        .into_iter()
        .map(|p| p.0)
        .collect::<Vec<_>>();
    for id in ["duxit/missing-input", "duxit/syntax-error"] {
        assert!(ids.iter().any(|s| s == id), "{report}");
    }
}

#[test]
fn javascript_option_names_do_not_imply_file_requirements() {
    let rule = r#"---
id: team/categories
severity: error
files: "**/*.html"
options:
  sources: [internal, external]
  files: [draft, final]
---
Check categories.

```check
js: check
```

```js rule
function check(file, report) {
  for (const el of file.elements) report(el, 'check category');
}
```
"#;
    let dir = pack_project(
        &[
            (".duxit/rules/categories.md", rule),
            ("a.html", "<p>Text</p>"),
        ],
        "{}",
    );
    let out = duxit(dir.path(), &["check", "--format", "json"]);
    assert_eq!(
        problems(&json(&out)),
        [("team/categories".into(), "a.html".into(), 1, 1)]
    );
}

#[test]
fn token_aliases_report_only_unknown_names_at_the_original_stylesheet_position() {
    let styles = ".card {
  --ok: var(--app-ink);
  --bad: var(--app-typo);
  --other: var(--other-token);
  /* duxit-ignore team/known-token: legacy palette */
  --old: var(--app-legacy);
}";
    for (path, start, end, line) in [
        ("card.css", "", "", 3),
        ("card.scss", "", "", 3),
        (
            "card.vue",
            "<template><p /></template>\n<style>\n",
            "\n</style>",
            5,
        ),
        ("card.svelte", "<p>Card</p>\n<style>\n", "\n</style>", 5),
    ] {
        let dir = pack_project(
            &[
                (TOKEN_RULE, TOKENS),
                ("dist/tokens.css", ":root { --app-ink: black; }"),
                (path, &format!("{start}{styles}{end}")),
            ],
            r#"{"mode":"strict"}"#,
        );
        let check = || duxit(dir.path(), &["check", path, "--format", "json"]);
        let out = check();
        let report = json(&out);
        assert_eq!(
            problems(&report),
            [("team/known-token".into(), path.into(), line, 14)],
            "{report}"
        );
        assert_eq!(out.status.code(), Some(1));
        assert!(
            report["problems"][0]["message"]
                .as_str()
                .unwrap()
                .contains("--app-typo")
        );
        assert!(duxit(dir.path(), &["baseline"]).status.success());
        assert!(check().status.success(), "{path}");
    }
}

/// Column of every name the rule reports, per file.
#[test]
fn custom_properties_are_checked_in_templates_and_scripts() {
    let rule = "---\nid: acme/token\nseverity: error\nfiles: \"src/**\"\noptions:\n  prefix: \"--op-\"\n  \
                sources: [\"tokens.css\", \"src/parent.html\"]\n  readers: [\"src/**/*.css\"]\n---\nTokens.\n\n\
                ```check\nbuiltin: custom-property-defined\n```\n";
    let html = r#"<p style="color: var(--op-bad1)" [style.top]="on ? 'var(--op-a)' : 'VAR( --op-bad2, red)'"></p>
<x [bg]="'hsl(from var(--op-bad3) h 40% 25%)'" gap="var(--op-a, var(--op-bad4))"></x>
<p [style.top]="'var(--op-size-' + n + ')'" [style.left]="`var(--op-bad5-${n})`" style="top: var(--op-bad6-{{n}}); left: var(--op-{{n}})"></p>
<p [style.--op-own]="x" [style.--op-unit.px]="3" style="--op-own2: 1px" [style]="{'--op-own3': y}"></p>
<p style="top: var(--op-own) var(--op-unit) var(--op-own2) var(--op-own3) var(--op-sheet)"></p>
<!-- <p style="color: var(--op-no)"></p> --><p>var(--op-no)</p>
@let c = 'var(--op-bad7)';
<!-- duxit-ignore acme/token: set by the parent -->
<p style="color: var(--op-no)"></p>
<style>.z { --op-sheet: 1px; color: var(--op-bad8) }</style>
"#;
    let ts = r#"// var(--op-no)
@Component({selector: "b", template: `<p [style.color]="'var(--op-bad1)'"></p><!-- var(--op-no) -->`,
  styles: [`p { --op-local: 1px; top: var(--op-local); /* var(--op-no) */ color: var(--op-bad2); }`]})
class B {
  x = "var(--op-bad3)"; y = `calc(var(--op-size-${n}) + var(--op-bad4-${n}))`; z = { "--op-key": 1 };
  f(e) { e.style.setProperty("--op-js", "1"); return "var(--op-js) var(--op-key) var(--op-a)"; }
  g(s) { return s.getPropertyValue("--op-a") || s.getPropertyValue("--op-bad5"); }
}
"#;
    let dir = pack_project(
        &[
            ("tokens.css", ":root { --op-a: 1px; --op-size-1: 1px; }\n"),
            (".duxit/rules/t.md", rule),
            ("src/a.html", html),
            ("src/b.ts", ts),
            (
                "src/c.vue",
                "<template><p :style=\"{color: 'var(--op-bad1)'}\" style=\"top: var(--op-own)\"/></template>\n<script>\nconst x = 'var(--op-bad2)';\n</script>\n<style>.a { --op-own: 1px; color: var(--op-bad3) }</style>\n",
            ),
            (
                "src/d.tsx",
                "const D = () => <p style={{color: \"var(--op-bad1)\", \"--op-own\": 1}} title=\"var(--op-bad2) var(--op-own)\"/>;\n",
            ),
            ("src/e.svelte", "<p style=\"color: var(--op-bad1)\">x</p>\n"),
            (
                "src/parent.html",
                "<x [style.--op-from-parent]=\"y\" [style.--op-unread]=\"y\" [style.--op-a]=\"y\"></x>\n",
            ),
            ("src/child.css", ".a { top: var(--op-from-parent); }\n"),
            (
                "src/child.scss",
                ".a { top: var(--op-size-#{$n}); left: var(--op-bad1-#{$n}); }\n",
            ),
        ],
        r#"{"plugins": []}"#,
    );
    let report = json(&duxit(
        dir.path(),
        &["check", "--cap", "0", "--format", "json"],
    ));
    let mut got = std::collections::BTreeMap::<String, Vec<String>>::new();
    for p in report["problems"].as_array().unwrap() {
        let path = p["path"].as_str().unwrap();
        let src = std::fs::read_to_string(dir.path().join(path)).unwrap();
        let line = src
            .lines()
            .nth(p["line"].as_u64().unwrap() as usize - 1)
            .unwrap();
        let at = &line[p["column"].as_u64().unwrap() as usize - 1..];
        let len = at
            .find(|c: char| !(c.is_alphanumeric() || c == '-'))
            .unwrap_or(at.len());
        got.entry(path.to_string())
            .or_default()
            .push(at[..len].to_string());
    }
    let bad = |n: usize| (1..=n).map(|i| format!("--op-bad{i}")).collect::<Vec<_>>();
    let mut a = bad(8);
    a[4] += "-";
    a[5] += "-";
    let mut b = bad(5);
    b[3] += "-";
    assert_eq!(got.remove("src/a.html"), Some(a));
    assert_eq!(got.remove("src/b.ts"), Some(b));
    assert_eq!(got.remove("src/c.vue"), Some(bad(3)));
    assert_eq!(got.remove("src/d.tsx"), Some(bad(2)));
    assert_eq!(got.remove("src/e.svelte"), Some(bad(1)));
    assert_eq!(
        got.remove("src/parent.html"),
        Some(vec!["--op-unread".to_string()])
    );
    assert_eq!(
        got.remove("src/child.scss"),
        Some(vec!["--op-bad1-".to_string()])
    );
    assert!(got.is_empty(), "{got:?}");
}

#[test]
fn template_only_check_requires_the_palette_even_with_a_matching_source() {
    let rule = TOKENS.replace(
        "sources: [\"dist/tokens.css\"]",
        "sources: [\"dist/tokens.css\", \"parent.js\"]",
    );
    let dir = pack_project(
        &[
            (TOKEN_RULE, &rule),
            ("parent.js", "el.style.setProperty('--app-theme', 'blue');"),
            (
                "child.html",
                r#"<p style="color: var(--app-ink); background: var(--app-theme)"></p>"#,
            ),
        ],
        r#"{"mode":"strict"}"#,
    );
    let check = || duxit(dir.path(), &["check", "child.html", "--format", "json"]);
    let out = check();
    let report = json(&out);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        problems(&report),
        [("duxit/missing-input".into(), TOKEN_RULE.into(), 1, 1)]
    );
    assert!(
        report["problems"][0]["message"]
            .as_str()
            .unwrap()
            .contains("npm run build:tokens")
    );
    write(dir.path(), "dist/tokens.css", ":root { --app-ink: black; }");
    assert!(problems(&json(&check())).is_empty());
}

#[test]
fn token_families_and_readers_are_scoped_to_the_configured_prefix() {
    let dir = pack_project(
        &[
            (TOKEN_RULE, TOKENS),
            ("dist/tokens.css", ":root { --app-size-1: 1px; }"),
            (
                "a.scss",
                ".a { --a: VAR(--app-size-#{$n}); --b: var(--app-#{$n}); --c: var(--app-old-#{$n}); color: VAR(--app-removed); }",
            ),
            (
                "b.ts",
                r#"@Component({styles: [`.a { --app-theme: red; content: "var(--app-string)"; }`]})
class Card {
    color = 'var(--app-theme)';
    f(el) { el.style.setProperty("--app-unused", "red"); }
}"#,
            ),
            (
                "c.js",
                r#"const x = `var(--app-size-${n}) ${ /* var(--app-comment) */ n }`;"#,
            ),
        ],
        "{}",
    );
    let check = || {
        json(&duxit(
            dir.path(),
            &["check", "--format", "json", "--cap", "0"],
        ))
    };
    let report = check();
    assert_eq!(problems(&report).len(), 2, "{report}");
    assert!(
        report["problems"][0]["message"]
            .as_str()
            .unwrap()
            .contains("--app-old-")
    );
    assert!(
        report["problems"][1]["message"]
            .as_str()
            .unwrap()
            .contains("--app-removed")
    );
    write(
        dir.path(),
        "duxit.json",
        r#"{"rules":{"team/known-token":{"readers":["*.scss"]}}}"#,
    );
    let report = check();
    assert_eq!(problems(&report).len(), 3, "{report}");
    assert!(
        report["problems"][2]["message"]
            .as_str()
            .unwrap()
            .contains("--app-unused")
    );
}

fn property_report(files: &[(&str, &str)], readers: bool) -> serde_json::Value {
    let config = if readers {
        r#"{"rules":{"team/known-token":{"readers":["*.css"]}}}"#
    } else {
        "{}"
    };
    let dir = pack_project(files, config);
    write(dir.path(), TOKEN_RULE, TOKENS);
    write(
        dir.path(),
        "dist/tokens.css",
        ":root { --app-gap-large: 1rem; }",
    );
    json(&duxit(
        dir.path(),
        &["check", "--format", "json", "--cap", "0"],
    ))
}

#[test]
fn only_style_declarations_and_object_keys_define_tokens() {
    let report = property_report(
        &[
            (
                "a.html",
                r#"<div title="--app-gap: deprecated" style="gap: var(--app-gap)"></div>
<div title="--app-text: deprecated" style="--label: 'var(--app-example)'"></div>
<div [style.color]="'var(--app-bound)'" title="var(--app-title)"></div>"#,
            ),
            (
                "b.js",
                r#"const note = "--app-tooltip: old"; const label = "var(--app-tooltip)";"#,
            ),
        ],
        true,
    );
    let messages: Vec<_> = report["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["message"].as_str().unwrap().split('`').nth(1).unwrap())
        .collect();
    assert_eq!(
        messages,
        ["--app-gap", "--app-bound", "--app-title", "--app-tooltip"],
        "{report}"
    );
}

#[test]
fn comments_around_var_arguments_preserve_exact_names() {
    let css = "color: var(/* theme */ --app-gap /* exact */); /* var(--app-comment) */";
    let report = property_report(
        &[
            ("a.html", &format!("<p style=\"{css}\"></p>")),
            ("b.css", &format!("p {{ {css} }}")),
            ("c.js", &format!("const css = '{css}';")),
            (
                "d.scss",
                ".a { --x: var(/* prefix */ --app-gap /* suffix */); }",
            ),
        ],
        false,
    );
    let hits = report["problems"].as_array().unwrap();
    assert_eq!(hits.len(), 4, "{report}");
    for hit in hits {
        assert_eq!(
            hit["message"],
            "`--app-gap` is not defined in the token files"
        );
    }
}

#[test]
fn svelte_style_directives_supply_local_and_external_readers() {
    let view = r#"<div style:--app-gap={gap} style="padding: var(--app-gap)"></div>
<div style:--app-outside={gap} style:--app-unused={gap}></div>"#;
    let report = property_report(
        &[
            ("a.svelte", view),
            ("b.css", ".b { margin: var(--app-outside); }"),
        ],
        true,
    );
    let hits = report["problems"].as_array().unwrap();
    assert_eq!(hits.len(), 2, "{report}");
    assert_eq!(
        hits[0]["message"],
        "`--app-unused` is set here, but nothing reads it"
    );
    assert_eq!(
        hits[0]["column"],
        view.lines().nth(1).unwrap().find("--app-unused").unwrap() + 1
    );
    assert_eq!(hits[1]["path"], "b.css");
}

#[test]
fn clearing_a_css_property_does_not_define_it_in_a_source() {
    let rule = TOKENS.replace("dist/tokens.css", "source.js");
    let dir = pack_project(
        &[
            (TOKEN_RULE, &rule),
            (
                "source.js",
                r#"el.style.setProperty("--app-gap", "");
el.style.setProperty("--app-size", ``, "important");
el.style.setProperty("--app-live", value);"#,
            ),
            (
                "a.css",
                ".a { gap: var(--app-gap); width: var(--app-size); height: var(--app-live); }",
            ),
        ],
        "{}",
    );
    let report = json(&duxit(dir.path(), &["check", "a.css", "--format", "json"]));
    assert_eq!(problems(&report).len(), 2, "{report}");
}

#[test]
fn cooked_script_token_names_keep_their_original_ranges() {
    let raw = r"\u002d\u002dapp-missing";
    let src = format!(
        r#"getComputedStyle(el).getPropertyValue('{raw}');
const color = 'var({raw})';
el.style.setProperty('\x2d\x2dapp-live', 'red');
const ok = 'var(--app-live)';"#
    );
    let report = property_report(&[("a.ts", &src)], false);
    let hits = report["problems"].as_array().unwrap();
    assert_eq!(hits.len(), 2, "{report}");
    for (hit, line) in hits.iter().zip(src.lines()) {
        let col = line.find(raw).unwrap() + 1;
        assert_eq!(hit["column"], col);
        assert_eq!(hit["endColumn"], col + raw.len());
        assert_eq!(
            hit["message"],
            "`--app-missing` is not defined in the token files"
        );
    }
}

/// A project set up with Duxit 0.4.2: its config, a project rule, a plugin
/// with a JavaScript rule and a baseline that 0.4.2 wrote. Every difference
/// from the findings 0.4.2 recorded must be listed here and in
/// docs/migration.md.
#[test]
fn files_not_fully_checked_are_always_counted() {
    let dir = tempfile::tempdir().unwrap();
    let write = |rel: &str, text: &str| std::fs::write(dir.path().join(rel), text).unwrap();
    let config = |setting: &str| {
        let text = format!(
            r#"{{"mode": "strict", "cap": 1, "plugins": ["@duxit/standard-rules", "@duxit/angular"],
                "rules": {{"duxit/syntax-error": {setting}}}}}"#
        );
        write("duxit.json", &text);
    };
    let count = || {
        let out = duxit(dir.path(), &["check", "--format", "json"]);
        (
            out.status.code(),
            json(&out)["summary"]["notFullyChecked"].clone(),
        )
    };
    config("{}");
    write("ok.css", ".a { color: red; }\n");
    assert_eq!(count(), (Some(0), 0.into()));
    let out = duxit(dir.path(), &["check"]);
    assert!(!stdout(&out).contains("not fully checked"));

    // Behind the cap of 1, and suppressed: both still count.
    write("a.css", ".a { color: red;\n");
    write(
        "b.css",
        "/* duxit-ignore duxit/syntax-error: kept for the old build */\n.b { color: red; } }\n",
    );
    assert_eq!(count(), (Some(0), 2.into()));
    for format in ["text", "pretty", "github"] {
        let out = duxit(dir.path(), &["check", "--format", format]);
        assert!(
            stdout(&out).contains("2 files were not fully checked"),
            "{format}: {}",
            stdout(&out)
        );
        assert!(stdout(&out).contains("To block on this"), "{format}");
    }
    // Nothing blocks during an edit.
    let out = duxit(dir.path(), &["check", "--phase", "edit"]);
    assert!(stdout(&out).contains("2 files were not fully checked."));
    // Only the suppressed one is left: no setting would block on it.
    std::fs::remove_file(dir.path().join("a.css")).unwrap();
    let out = duxit(dir.path(), &["check", "--format", "pretty"]);
    assert!(!stdout(&out).contains("Clean"), "{}", stdout(&out));
    assert!(!stdout(&out).contains("To block"), "{}", stdout(&out));

    // The setting that the note names blocks. `off` is a choice: no count.
    write("a.css", ".a { color: red;\n");
    config(r#"{"severity": "error"}"#);
    assert_eq!(count(), (Some(1), 2.into()));
    config(r#"{"severity": "off"}"#);
    assert_eq!(count(), (Some(0), 0.into()));
}

/// Biome panics on this input. It once ended the whole check with exit code 101.
#[test]
fn a_file_that_crashes_the_parser_does_not_stop_the_check() {
    let dir = tempfile::tempdir().unwrap();
    let write = |rel: &str, text: &str| std::fs::write(dir.path().join(rel), text).unwrap();
    write("duxit.json", r#"{"plugins": ["@duxit/standard-rules"]}"#);
    write("a.svelte", "é{#each");
    write("b.vue", "<template><div#{!important}</template>");
    write("c.svelte", "<p tabindex=\"5\"></p>");
    // No crash, but an error position inside a character.
    write("d.svelte", "<p>日本語{#if");
    let out = duxit(dir.path(), &["check", "--format", "json"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(!stderr(&out).contains("panicked"), "{}", stderr(&out));
    let report = json(&out);
    assert_eq!(report["summary"]["notFullyChecked"], 3);
    let problems = report["problems"].as_array().unwrap();
    let found = |path: &str, rule: &str| {
        problems
            .iter()
            .any(|p| p["path"] == path && p["rule"] == rule)
    };
    assert!(found("a.svelte", "duxit/syntax-error"));
    assert!(found("b.vue", "duxit/syntax-error"));
    assert!(found("c.svelte", "duxit/no-positive-tabindex"));
    assert!(found("d.svelte", "duxit/syntax-error"));
}

#[test]
fn a_parser_crash_keeps_the_baseline() {
    let dir = tempfile::tempdir().unwrap();
    let write = |rel: &str, text: &str| std::fs::write(dir.path().join(rel), text).unwrap();
    write(
        "duxit.json",
        r#"{"mode": "strict", "plugins": ["@duxit/standard-rules"], "rules": {
            "duxit/no-positive-tabindex": {"severity": "error"},
            "duxit/syntax-error": {"severity": "off"}}}"#,
    );
    write("a.svelte", "<p tabindex=\"5\">é</p>");
    assert!(duxit(dir.path(), &["baseline"]).status.success());
    write("a.svelte", "<p tabindex=\"5\">é</p>{#each");
    let out = duxit(dir.path(), &["baseline"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("the parser crashed on a.svelte"));
    write("a.svelte", "<p tabindex=\"5\">é</p>");
    assert_eq!(duxit(dir.path(), &["check"]).status.code(), Some(0));
}

#[test]
fn a_token_file_that_crashes_the_parser_gives_no_false_errors() {
    let dir = tempfile::tempdir().unwrap();
    let write = |rel: &str, text: &str| {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let crash = ":root { --app-ink: black; }\n@layer base );\n";
    write("duxit.json", r#"{"mode": "strict"}"#);
    write(
        ".duxit/rules/known-token.md",
        "---\nid: team/known-token\nseverity: error\nfiles: [\"src/*.{scss,html,ts}\"]\noptions:\n  prefix: \"--app-\"\n  sources: [\"dist/tokens.css\"]\n---\nUse a known token.\n\n```check\nbuiltin: custom-property-defined\n```\n",
    );
    write("dist/tokens.css", crash);
    write("src/a.scss", ".a { color: var(--app-ink); }");
    let out = duxit(dir.path(), &["check", "--format", "json", "src/a.scss"]);
    let problems = &json(&out)["problems"];
    assert_eq!(problems.as_array().unwrap().len(), 1, "{problems}");
    assert_eq!(problems[0]["rule"], "duxit/missing-input");
    let message = problems[0]["message"].as_str().unwrap();
    assert!(message.contains("the parser crashed on dist/tokens.css"));

    // Code that a checked file reads: its rule says that it did not run.
    write("dist/tokens.css", ":root { --app-other: black; }");
    let html = format!("<style>{crash}</style>\n<p style=\"color: var(--app-ink)\"></p>");
    let ts = format!(
        "@Component({{ template: '<p style=\"color: var(--app-ink)\"></p>', styles: `{crash}` }})\nclass A {{}}"
    );
    write("src/_theme.scss", crash);
    write("src/a.scss", "@use 'theme';\n.a { color: var(--app-ink); }");
    write("src/b.html", &html);
    write("src/c.ts", &ts);
    for (file, crashed) in [
        ("src/a.scss", "src/_theme.scss"),
        ("src/b.html", "src/b.html"),
        ("src/c.ts", "src/c.ts"),
    ] {
        let out = duxit(dir.path(), &["check", "--format", "json", file]);
        let problems = &json(&out)["problems"];
        assert_eq!(problems.as_array().unwrap().len(), 1, "{problems}");
        assert_eq!(problems[0]["rule"], "duxit/missing-input");
        let message = problems[0]["message"].as_str().unwrap();
        let says = format!("the parser crashed on {crashed}");
        assert!(message.contains(&says), "{message}");
    }
    assert_eq!(duxit(dir.path(), &["baseline"]).status.code(), Some(2));
}

/// Rules that need something to be present would report it as missing.
#[test]
fn no_rule_runs_on_a_file_that_crashed_the_parser() {
    let dir = tempfile::tempdir().unwrap();
    let write = |rel: &str, text: &str| std::fs::write(dir.path().join(rel), text).unwrap();
    write(
        "duxit.json",
        r#"{"mode": "strict", "plugins": ["@duxit/standard-rules", "@duxit/angular"], "rules": {"duxit/reduced-motion": {"severity": "error"}}}"#,
    );
    write(
        "a.vue",
        "<style>.a { transition: color 1s; }</style>\n<style>\n@media (prefers-reduced-motion: reduce) { .a { transition: none; } }\n@layer base );\n</style>",
    );
    let out = duxit(dir.path(), &["check", "--format", "json"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let problems = &json(&out)["problems"];
    assert_eq!(problems.as_array().unwrap().len(), 1, "{problems}");
    assert_eq!(problems[0]["rule"], "duxit/syntax-error");
}

/// The system's default stack overflowed at about 4,000 levels.
#[test]
fn deep_nesting_does_not_crash() {
    let dir = tempfile::tempdir().unwrap();
    let write = |rel: &str, text: String| std::fs::write(dir.path().join(rel), text).unwrap();
    write(
        "duxit.json",
        r#"{"mode": "strict", "plugins": ["@duxit/standard-rules", "@duxit/angular"],
            "rules": {"duxit/syntax-error": {"severity": "error"}}}"#
            .into(),
    );
    let nest = |open: &str, close: &str| open.repeat(10_000) + &close.repeat(10_000);
    write("a.ts", nest("function f(){", "}"));
    let out = duxit(dir.path(), &["check"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    // These parsers stop at their own limit. The rest of the file is not
    // checked, which this severity turns into a failure.
    write("a.scss", nest(".a{", "}"));
    write("a.html", nest("<div>", "</div>"));
    let out = duxit(dir.path(), &["check", "--format", "json"]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    for file in ["a.scss", "a.html"] {
        let problems = &json(&out)["problems"];
        let found = |p: &serde_json::Value| {
            let message = p["message"].as_str().unwrap();
            p["path"] == file
                && p["rule"] == "duxit/syntax-error"
                && message.contains("is nested too deeply")
        };
        assert!(problems.as_array().unwrap().iter().any(found), "{file}");
    }
}

/// The large stack for deep nesting must leave memory for the check.
#[cfg(target_os = "linux")]
#[test]
fn checks_with_little_address_space() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "duxit.json",
        r#"{"plugins":["@duxit/standard-rules", "@duxit/angular"]}"#,
    );
    for i in 0..300 {
        let text = format!("export const a{i} = [1, 2].join('-');\n");
        write(dir.path(), &format!("src/f{i}.ts"), &text);
    }
    for kb in [200_000, 400_000, 560_000, 600_000] {
        let run = format!("ulimit -v {kb}; {} check", env!("CARGO_BIN_EXE_duxit"));
        let mut sh = Command::new("sh");
        let out = sh.args(["-c", &run]).current_dir(dir.path()).output();
        let out = out.unwrap();
        assert!(out.status.success(), "{kb}: {}", stderr(&out));
    }
}

/// Rule, path, line, column, severity, blocking, baselined.
type Row = (String, String, u64, u64, String, bool, bool);

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let (from, to) = {
            let entry = entry.unwrap();
            (entry.path(), to.join(entry.file_name()))
        };
        if from.is_dir() {
            copy(&from, &to);
        } else {
            std::fs::copy(from, to).unwrap();
        }
    }
}

/// The findings that `version` reported in its migration project, and those
/// of this build after the upgrade step in `docs/migration.md`: add
/// `@duxit/no-px`. Both runs must block.
fn upgraded(version: &str) -> (Vec<Row>, Vec<Row>) {
    let migration = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/migration");
    let before = std::fs::read_to_string(migration.join(format!("{version}.json"))).unwrap();
    let before: serde_json::Value = serde_json::from_str(&before).unwrap();
    let dir = tempfile::tempdir().unwrap();
    copy(&migration.join(version), dir.path());
    let config = std::fs::read_to_string(dir.path().join("duxit.json")).unwrap();
    let config = config.replace(r#""plugins": ["#, r#""plugins": ["@duxit/no-px", "#);
    write(dir.path(), "duxit.json", &config);
    let out = duxit(dir.path(), &["check", "--format", "json"]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    let after = json(&out)["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            serde_json::from_value(serde_json::json!([
                p["rule"],
                p["path"],
                p["line"],
                p["column"],
                p["severity"],
                p["blocking"],
                p["baselined"]
            ]))
            .unwrap()
        })
        .collect();
    (
        serde_json::from_value(before["problems"].clone()).unwrap(),
        after,
    )
}

#[test]
fn upgrade_from_0_6_0_adds_only_the_new_rules() {
    let (mut before, mut after) = upgraded("v0.6.0");
    before.extend(
        [
            ("duxit/click-needs-button", "src/Card.svelte", 2, 6),
            ("duxit/click-needs-button", "src/Card.vue", 3, 8),
            ("duxit/click-needs-button", "src/new.html", 2, 6),
            ("duxit/img-alt", "src/App.tsx", 1, 50),
            ("duxit/img-alt", "src/Card.svelte", 1, 1),
            ("duxit/img-alt", "src/Card.vue", 2, 3),
        ]
        .map(|(rule, path, line, column)| -> Row {
            let warning = "warning".into();
            (
                rule.into(),
                path.into(),
                line,
                column,
                warning,
                false,
                false,
            )
        }),
    );
    before.sort();
    after.sort();
    assert_eq!(after, before);
}

#[test]
fn upgrade_from_0_4_2_changes_only_documented_findings() {
    let (before, after) = upgraded("v0.4.2");
    let row = |rule: &str, path: &str, line, column, severity: &str, blocking| -> Row {
        (
            rule.into(),
            path.into(),
            line,
            column,
            severity.into(),
            blocking,
            false,
        )
    };
    let removed = [
        // 0.6.0: Tailwind class bindings, Tailwind at-rules and top-level `return` parse.
        row("duxit/syntax-error", "build.js", 2, 22, "warning", false),
        row(
            "duxit/syntax-error",
            "src/app/card.component.html",
            1,
            20,
            "warning",
            false,
        ),
        row(
            "duxit/syntax-error",
            "src/styles/utilities.css",
            1,
            9,
            "warning",
            false,
        ),
        // 0.6.0: no-join-comma skips test files and is a warning.
        row(
            "duxit/no-join-comma",
            "src/app/card.component.spec.ts",
            1,
            31,
            "error",
            true,
        ),
        row("duxit/no-join-comma", "build.js", 3, 13, "error", true),
        row(
            "duxit/no-join-comma",
            "src/app/summary.ts",
            1,
            45,
            "error",
            true,
        ),
    ];
    let added = [
        row("duxit/no-join-comma", "build.js", 3, 13, "warning", false),
        row(
            "duxit/no-join-comma",
            "src/app/summary.ts",
            1,
            45,
            "warning",
            false,
        ),
        // 1.0.0: a new rule.
        row(
            "duxit/click-needs-button",
            "src/app/card.component.html",
            2,
            9,
            "warning",
            false,
        ),
        row(
            "duxit/click-needs-button",
            "src/app/list.component.html",
            7,
            6,
            "warning",
            false,
        ),
        // 0.5.1: custom-property-defined checks var() in custom property values.
        row(
            "acme/known-token",
            "src/styles/theme.scss",
            1,
            28,
            "error",
            true,
        ),
    ];
    let mut expected: Vec<Row> = before
        .into_iter()
        .filter(|r| !removed.contains(r))
        // 1.0.0: `opacity: 0.8` on hover only dims.
        .filter(|r| r.0 != "duxit/hover-needs-fallback")
        .collect();
    expected.extend(added);
    let sort = |mut v: Vec<Row>| {
        v.sort();
        v
    };
    assert_eq!(sort(after.clone()), sort(expected));
    // Every other problem the 0.4.2 baseline recorded is still baselined.
    assert_eq!(after.iter().filter(|r| r.6).count(), 7);
}

#[test]
fn fix_leaves_px_when_the_file_changes_the_root_size() {
    let css = "html { font-size: 62.5%; }\n.a { gap: 20px; }\n";
    let dir = pack_project(
        &[("a.css", css)],
        r#"{"plugins": ["@duxit/standard-rules", "@duxit/no-px"]}"#,
    );
    let read = || std::fs::read_to_string(dir.path().join("a.css")).unwrap();
    duxit(dir.path(), &["check", "--fix"]);
    assert_eq!(read(), css);
    // The project says what a rem is.
    let config = r#"{"plugins": ["@duxit/standard-rules", "@duxit/no-px"],
        "rules": {"duxit/no-px": {"base": 10}}}"#;
    write(dir.path(), "duxit.json", config);
    duxit(dir.path(), &["check", "--fix"]);
    assert_eq!(read(), css.replace("20px", "2rem"));
}

#[test]
fn json_files_can_start_with_a_byte_order_mark() {
    let dir = pack_project(
        &[("a.css", ".a { gap: 20px; }\n")],
        "\u{feff}{\"plugins\": [\"@duxit/no-px\"]}",
    );
    let out = duxit(dir.path(), &["check", "--format", "json"]);
    assert_eq!(problems(&json(&out)).len(), 1, "{}", stderr(&out));
}

#[test]
fn a_closed_pipe_is_not_a_crash() {
    let dir = pack_project(
        &[("a.css", &".a { gap: 20px; }\n".repeat(3000))],
        r#"{"plugins": ["@duxit/standard-rules", "@duxit/no-px"]}"#,
    );
    let mut child = Command::new(env!("CARGO_BIN_EXE_duxit"))
        .args(["check", "--cap", "0", "--format", "json"])
        .current_dir(dir.path())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(141));
    assert_eq!(stderr(&out), "");
}

#[test]
fn translations_in_node_modules_are_not_the_projects() {
    let xlf = |id: &str| format!("<trans-unit id=\"{id}\"></trans-unit>");
    let dir = pack_project(
        &[
            ("a.html", "<p i18n=\"@@mine\">x</p>"),
            ("messages.xlf", &xlf("mine")),
            ("node_modules/lib/messages.xlf", &xlf("theirs")),
        ],
        r#"{"plugins": ["@duxit/angular"]}"#,
    );
    let out = duxit(dir.path(), &["check", "--format", "json"]);
    assert_eq!(problems(&json(&out)), []);
}
