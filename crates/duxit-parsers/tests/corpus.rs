//! The template layer on the synthetic corpus: every valid template parses
//! with no error, and elements and blocks match the oracle facts
//! (`scripts/corpus_facts.py`) by name and line:col.

use duxit_parsers::{template, typescript};
use std::path::{Path, PathBuf};

fn corpus(dir: &str, ext: &str) -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus")
        .join(dir);
    let mut files: Vec<_> = std::fs::read_dir(root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == ext))
        .collect();
    files.sort();
    files
}

fn line_col(src: &str, offset: usize) -> String {
    let before = &src[..offset];
    let line = before.matches('\n').count() + 1;
    let col = before.rsplit('\n').next().unwrap().chars().count() + 1;
    format!("{line}:{col}")
}

/// Facts of the given kinds, as `kind name L:C`, sorted.
fn expected(path: &Path, kinds: &[&str]) -> Vec<String> {
    let facts = std::fs::read_to_string(format!("{}.facts", path.display())).unwrap();
    let mut v: Vec<String> = facts
        .lines()
        .filter(|l| kinds.iter().any(|k| l.starts_with(&format!("{k} "))))
        .map(str::to_string)
        .collect();
    v.sort();
    v
}

fn actual(
    src: &str,
    pos: impl Fn(usize) -> usize,
    t: &template::Template,
    prefix: &str,
) -> Vec<String> {
    let mut v: Vec<String> = t
        .elements
        .iter()
        .map(|e| {
            format!(
                "{prefix}element {} {}",
                e.name,
                line_col(src, pos(e.span.start))
            )
        })
        .chain(t.blocks.iter().map(|b| {
            format!(
                "{prefix}block {} {}",
                b.name,
                line_col(src, pos(b.span.start))
            )
        }))
        .collect();
    v.sort();
    v
}

#[test]
fn templates_match_oracle_elements_and_blocks() {
    let files = corpus("html", "html");
    assert!(files.len() >= 20);
    for path in files {
        let src = std::fs::read_to_string(&path).unwrap();
        let t = template::parse(&src);
        let name = path.file_name().unwrap().to_string_lossy();
        if !name.starts_with("malformed") {
            assert!(t.errors.is_empty(), "{name}: {:?}", t.errors);
        }
        if name.starts_with("malformed") {
            continue;
        }
        assert_eq!(
            actual(&src, |o| o, &t, ""),
            expected(&path, &["element", "block"]),
            "{name}"
        );
    }
}

#[test]
fn inline_templates_map_back_to_the_ts_file() {
    let mut templates = 0;
    for path in corpus("ts", "ts") {
        let src = std::fs::read_to_string(&path).unwrap();
        let name = path.file_name().unwrap().to_string_lossy();
        if name.starts_with("malformed") {
            continue;
        }
        let found = typescript::inline_templates(&src);
        assert_eq!(found.syntax_error, None, "{name}");
        let mut got = Vec::new();
        for tpl in &found.templates {
            templates += 1;
            let t = template::parse(tpl.text());
            assert!(t.errors.is_empty(), "{name}: {:?}", t.errors);
            got.extend(actual(&src, |o| tpl.source_offset(o), &t, "tpl-"));
        }
        got.sort();
        assert_eq!(
            got,
            expected(&path, &["tpl-element", "tpl-block"]),
            "{name}"
        );
    }
    assert_eq!(templates, 10);
}
