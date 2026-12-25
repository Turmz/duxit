//! `duxit import` with a synthetic OpenPurpose export.

use duxit_core::rule::Rule;
use serde_json::{Value, json};
use std::path::Path;
use std::process::{Command, Stdio};

const EXPORT: &str = include_str!("../../../tests/openpurpose/export.json");
const CHECKBOX: &str = ".duxit/proposals/acme--use-acme-checkbox-not-a-native-one.md";

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("duxit.json"), r#"{"mode": "strict"}"#).unwrap();
    std::fs::write(
        dir.path().join(".openpurpose.json"),
        r#"{"project": "acme/shop"}"#,
    )
    .unwrap();
    dir
}

/// Import `export`: the exit code, and both outputs together.
fn import(root: &Path, export: &str, args: &[&str]) -> (i32, String) {
    std::fs::write(root.join("export.json"), export).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_duxit"))
        .args(["import", "export.json"])
        .args(args)
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("experimental"), "{stderr}");
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    (out.status.code().unwrap(), stdout + &stderr)
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

fn proposals(root: &Path) -> Vec<String> {
    duxit_core::proposal::pending(root).unwrap()
}

/// The export with only the checkbox section, after `change`.
fn checkbox(change: impl FnOnce(&mut Value)) -> String {
    let mut export: Value = serde_json::from_str(EXPORT).unwrap();
    let mut doc = export["documents"][1].take();
    doc["sections"].as_array_mut().unwrap().truncate(1);
    change(&mut doc["sections"][0]);
    export["documents"] = json!([doc]);
    export.to_string()
}

fn replace(from: &str, to: &str) -> String {
    checkbox(|s| {
        let body = s["body"].as_str().unwrap();
        assert!(body.contains(from));
        s["body"] = json!(body.replace(from, to));
    })
}

/// What `duxit accept` does, without its terminal.
fn accept(root: &Path, id: &str) {
    let root = dunce::canonicalize(root).unwrap();
    let shown = duxit_core::proposal::read(&root, id).unwrap();
    duxit_core::proposal::accept(&root, id, &shown).unwrap();
}

#[test]
fn only_the_rules_of_this_project_become_proposals() {
    let dir = project();
    let root = dir.path();
    let (code, out) = import(root, EXPORT, &[]);
    assert_eq!(code, 1, "a rule without a pass example is refused: {out}");
    assert!(out.contains("acme/ask-about-tables: not imported"), "{out}");
    assert!(
        out.contains(
            "4 rules: 3 proposed, 0 unchanged, 1 not imported. 1 guideline without a check"
        ),
        "{out}"
    );
    // The scope with a stack cannot be expressed: the person is told.
    assert_eq!(out.matches("limited to some repositories").count(), 1);
    assert!(!root.join(".duxit/rules").exists(), "nothing is active yet");
    assert_eq!(
        proposals(root),
        [
            "acme--no-blink",
            "acme--use-acme-checkbox-not-a-native-one",
            "acme-group--no-marquee"
        ]
    );
    let rule = Rule::parse(&read(root, CHECKBOX), "test").unwrap();
    assert_eq!(rule.files, ["frontend/**"]);
    assert_eq!(rule.severity, duxit_core::rule::Severity::Warning);
    assert_eq!(
        rule.message.as_deref(),
        Some("Use acme-checkbox: not a \"native\" one")
    );

    // Accepted, the rule works in its scope, without the export.
    accept(root, "acme--use-acme-checkbox-not-a-native-one");
    std::fs::remove_file(root.join("export.json")).unwrap();
    for folder in ["frontend", "backend"] {
        std::fs::create_dir(root.join(folder)).unwrap();
        std::fs::write(
            root.join(folder).join("a.html"),
            "<input type=\"checkbox\">\n",
        )
        .unwrap();
    }
    let out = Command::new(env!("CARGO_BIN_EXE_duxit"))
        .args(["check", "--format", "json"])
        .current_dir(root)
        .output()
        .unwrap();
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    let problems = report["problems"].as_array().unwrap();
    assert_eq!(problems.len(), 1, "{report}");
    assert_eq!(problems[0]["path"], "frontend/a.html");
}

#[test]
fn the_project_is_never_guessed() {
    let dir = project();
    let root = dir.path();
    let (code, out) = import(root, EXPORT, &["--project", "acme/billing"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        proposals(root),
        [
            "acme--no-blink",
            "acme--only-for-billing",
            "acme-group--no-marquee"
        ]
    );
    std::fs::remove_dir_all(root.join(".duxit")).unwrap();
    std::fs::remove_file(root.join(".openpurpose.json")).unwrap();
    for args in [&[][..], &["--project", "acme/unknown"]] {
        let (code, out) = import(root, EXPORT, args);
        assert_eq!(code, 2, "{out}");
        assert!(out.contains("acme/shop, acme/billing"), "{out}");
        assert!(!root.join(".duxit").exists());
    }
}

#[test]
fn a_repeated_import_changes_nothing_and_a_conflict_keeps_the_pending_text() {
    let dir = project();
    let root = dir.path();
    let same = checkbox(|_| {});
    assert_eq!(import(root, &same, &[]).0, 0);
    let pending = read(root, CHECKBOX);
    let (code, out) = import(root, &same, &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("0 proposed, 1 unchanged"), "{out}");

    // Another text for a rule that waits for review.
    let changed = replace("that we tested", "that we tested twice");
    let (code, out) = import(root, &changed, &[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("is pending with other text"), "{out}");
    assert_eq!(read(root, CHECKBOX), pending);

    // Accepted: the same export is unchanged, and a new text is an update
    // that leaves the active rule alone until a person accepts it.
    accept(root, "acme--use-acme-checkbox-not-a-native-one");
    let file = ".duxit/rules/use-acme-checkbox-not-a-native-one.md";
    assert!(import(root, &same, &[]).1.contains("1 unchanged"));
    let (code, out) = import(root, &changed, &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("differs from the active rule"), "{out}");
    assert_eq!(read(root, file), pending);
    assert!(read(root, CHECKBOX).contains("tested twice"));
    // Back to the active text, while the other one still waits.
    let (code, out) = import(root, &same, &[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("is pending with other text"), "{out}");
}

#[test]
fn a_section_that_is_not_a_good_rule_is_refused() {
    let dir = project();
    let root = dir.path();
    let refused = |export: &str| {
        let (code, out) = import(root, export, &[]);
        assert_eq!(code, 1, "{out}");
        assert!(out.contains("not imported: "), "{out}");
        assert!(!root.join(".duxit").exists(), "{out}");
    };
    // The pass example has a problem, the check is unknown, and the heading
    // gives no id.
    refused(&replace(
        "<acme-checkbox></acme-checkbox>",
        "<input type=checkbox>",
    ));
    refused(&replace("template.element:", "template.nothing:"));
    refused(&checkbox(|s| s["heading"] = json!("…")));
    // A wrong file is an error, not an empty import.
    let v2 = EXPORT.replacen("\"version\": 1", "\"version\": 2", 1);
    for export in ["{}", "PK", &v2] {
        assert_eq!(import(root, export, &[]).0, 2);
    }
}

/// Import the checkbox section with this scope, and return the output.
fn scoped(change: impl FnOnce(&mut Value)) -> (i32, String) {
    let dir = project();
    std::fs::create_dir(dir.path().join("frontend")).unwrap();
    std::fs::write(dir.path().join("frontend/a.html"), "<p>Hi</p>\n").unwrap();
    let mut export: Value = serde_json::from_str(&checkbox(|_| {})).unwrap();
    change(&mut export["scopes"][0]);
    import(dir.path(), &export.to_string(), &[])
}

#[test]
fn a_scope_that_a_rule_cannot_express_is_refused_or_noted() {
    let (code, out) = scoped(|_| {});
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains("matches no file"), "{out}");
    let (_, out) = scoped(|s| s["path_globs"] = json!(["frontend/**", "Frontend/**"]));
    assert!(out.contains("`Frontend/**` matches no file"), "{out}");
    assert!(!out.contains("`frontend/**` matches no file"), "{out}");
    let (_, out) = scoped(|s| s["path_globs"] = json!([]));
    assert!(out.contains("applies to the whole project"), "{out}");
    for glob in ["!backend/**", "!(backend)/**", "(a|b)/**", "app/[slug]/**"] {
        let (code, out) = scoped(|s| s["path_globs"] = json!([glob]));
        assert_eq!(code, 1, "{out}");
        assert!(out.contains(glob), "{out}");
    }
    let (_, out) = scoped(|s| s["stacks"] = json!(["angular"]));
    assert!(out.contains("covers only the paths"), "{out}");
    // A pattern must not control the terminal or fake a line of output.
    for glob in ["(\u{1b}[2J\nx: proposed", "\u{1b}[2J\nx: proposed"] {
        let (_, out) = scoped(|s| s["path_globs"] = json!([glob]));
        assert!(out.contains("u{1b}") && !out.contains('\u{1b}'), "{out}");
        assert!(!out.lines().any(|l| l.starts_with("x:")), "{out}");
    }
}

#[test]
fn two_sections_with_one_id_are_both_refused() {
    let dir = project();
    let mut export: Value = serde_json::from_str(&checkbox(|_| {})).unwrap();
    let mut other = export["documents"][0]["sections"][0].clone();
    other["heading"] = json!("Use acme checkbox (not a native one)");
    export["documents"][0]["sections"]
        .as_array_mut()
        .unwrap()
        .push(other);
    let (code, out) = import(dir.path(), &export.to_string(), &[]);
    assert_eq!(code, 1, "{out}");
    assert_eq!(out.matches("more than one section").count(), 2, "{out}");
    assert!(!dir.path().join(".duxit").exists());
}

#[test]
fn every_check_block_that_a_rule_file_accepts_is_found() {
    for fence in ["``` check ", "```check yaml", "  ```check"] {
        let dir = project();
        let (code, out) = import(dir.path(), &replace("```check", fence), &[]);
        assert_eq!(code, 0, "{fence}: {out}");
        assert!(out.contains("1 rule: 1 proposed"), "{fence}: {out}");
    }
}

#[test]
fn a_section_cannot_hide_text_from_the_reviewer() {
    for hidden in [
        "\u{1b}[8mhidden\u{1b}[0m",
        "shown\rhidden",
        "\u{202e}hidden",
        "\u{e0069}\u{e0067}",
        "zero\u{200b}width",
    ] {
        let dir = project();
        let (code, out) = import(dir.path(), &replace("that we tested", hidden), &[]);
        assert_eq!(code, 1, "{out}");
        assert!(out.contains("invisible characters"), "{out}");
    }
    let export = checkbox(|s| s["heading"] = json!("Use \u{202e}evil checkbox"));
    let (code, out) = import(project().path(), &export, &[]);
    assert_eq!(code, 1, "{out}");
    let export = replace("that we tested", "that 👩‍💻 tested");
    assert_eq!(import(project().path(), &export, &[]).0, 0);
    assert_eq!(
        duxit_core::proposal::visible("a\u{1b}[8m\r\n\tb\rc"),
        "a\\u{1b}[8m\n\tb\\u{d}c"
    );
}

#[test]
fn a_project_is_found_as_openpurpose_finds_it() {
    let shop = |e: &mut Value| e["projects"][1]["slug"] = json!("shop");
    for (asked, change, code, says) in [
        ("shop", None, 0, "proposed"),
        ("acme/store", None, 0, "proposed"),
        ("Store", None, 0, "proposed"),
        ("shop", Some(shop), 2, "can be: acme/shop, other/shop"),
    ] {
        let dir = project();
        let mut export: Value = serde_json::from_str(&checkbox(|_| {})).unwrap();
        if let Some(change) = change {
            change(&mut export);
            export["projects"][1]["organization"] = json!("org-2");
        }
        let file = json!({ "project": asked }).to_string();
        std::fs::write(dir.path().join(".openpurpose.json"), file).unwrap();
        let (got, out) = import(dir.path(), &export.to_string(), &[]);
        assert_eq!(got, code, "{asked}: {out}");
        assert!(out.contains(says), "{asked}: {out}");
    }
}
