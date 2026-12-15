//! Checks for the Phase 0 spike: the corpus is complete, the harness logic is
//! right, and the parsers keep the results in `docs/spike.md`.

use duxit_parser_spike::spike::{
    self, Candidate, CorpusFile, Fact, LineIndex, Report, compare, pct, template,
};
use std::path::PathBuf;

fn candidate(name: &str) -> Candidate {
    spike::candidates()
        .into_iter()
        .find(|c| c.name == name)
        .expect("candidate exists")
}

fn corpus(ext: &str) -> Vec<CorpusFile> {
    spike::load_corpus(&spike::corpus_root(), ext).expect("corpus loads")
}

fn run(name: &str, files: &[CorpusFile]) -> Report {
    spike::evaluate(&candidate(name), files, 0)
}

fn only(files: Vec<CorpusFile>, names: &[&str]) -> Vec<CorpusFile> {
    files
        .into_iter()
        .filter(|f| names.iter().any(|n| f.rel.ends_with(n)))
        .collect()
}

/// A fresh, empty folder under the system temp dir.
fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("duxit-spike-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

// ------------------------------------------------------------ corpus + harness

#[test]
fn corpus_has_about_fifty_files_with_facts() {
    let total: usize = ["ts", "html", "scss"].iter().map(|e| corpus(e).len()).sum();
    assert!(total >= 50, "corpus has {total} files");
    for ext in ["ts", "html", "scss"] {
        let files = corpus(ext);
        assert!(
            files.iter().any(|f| f.expect_error),
            "{ext}: no malformed sample"
        );
        for f in &files {
            assert!(f.has_facts, "{}: no .facts file", f.rel);
            assert!(
                f.expect_error || !f.expected.is_empty(),
                "{}: no facts",
                f.rel
            );
        }
    }
}

#[test]
fn line_index_counts_chars_not_bytes() {
    let src = "ab\næø<x>\n🇩🇰<y>";
    let idx = LineIndex::new(src);
    assert_eq!(idx.line_col(0), (1, 1));
    assert_eq!(idx.line_col(src.find("<x>").unwrap()), (2, 3));
    assert_eq!(idx.line_col(src.find("<y>").unwrap()), (3, 3));
}

#[test]
fn compare_counts_missing_wrong_position_and_extra() {
    let expected = vec![
        Fact::new("element", "a", (1, 1)),
        Fact::new("element", "b", (2, 1)),
    ];
    let actual = vec![
        Fact::new("element", "a", (1, 1)),
        Fact::new("element", "b", (2, 5)),
        Fact::new("element", "span", (3, 1)),
    ];
    let s = compare(&expected, &actual);
    assert_eq!((s.expected, s.found, s.exact), (2, 2, 1));
    assert_eq!(s.extra, vec![Fact::new("element", "span", (3, 1))]);
    let s = compare(&expected, &actual[..1]);
    assert_eq!((s.found, s.missing.len(), s.extra.len()), (1, 1, 0));
}

#[test]
fn zero_denominator_is_not_a_percentage() {
    assert_eq!(pct(0, 0), None);
    assert_eq!(pct(1, 2), Some(50.0));
}

#[test]
fn missing_corpus_root_is_an_error() {
    let missing = std::env::temp_dir().join("duxit-spike-does-not-exist");
    assert!(spike::load_corpus(&missing, "html").is_err());
}

#[test]
fn non_utf8_files_are_skipped() {
    let dir = temp_dir("utf8");
    std::fs::write(dir.join("bad.html"), [0xff, 0xfe, b'<']).unwrap();
    std::fs::write(dir.join("good.html"), "<p>ok</p>").unwrap();
    let files = spike::load_corpus(&dir, "html").unwrap();
    assert_eq!(files.len(), 1);
    assert!(!files[0].has_facts);
    let r = run("biome_html_parser (angular)", &files);
    // No facts: nothing to score, so no percentage either.
    assert_eq!(r.files_with_facts, 0);
    assert_eq!(r.found_pct(), None);
}

#[test]
fn every_candidate_runs_without_panic() {
    for c in spike::candidates() {
        let files = corpus(c.language.extension());
        // Call the adapter directly: a panic fails this test.
        for f in &files {
            let _ = (c.facts)(&f.path, &f.src);
        }
        let r = spike::evaluate(&c, &files, 1);
        assert!(r.panics.is_empty(), "{}: {:?}", c.name, r.panics);
        assert_eq!(r.times.len(), files.len(), "{}", c.name);
        assert!(r.malformed_files >= 1, "{}", c.name);
    }
}

// ------------------------------------------------------------ TypeScript

fn ts_corpus() -> Vec<CorpusFile> {
    let mut files = corpus("ts");
    for f in &mut files {
        f.expected
            .retain(|e| spike::ts::TS_KINDS.contains(&e.kind.as_str()));
    }
    files
}

#[test]
fn oxc_and_swc_find_every_ts_fact() {
    for name in ["oxc_parser", "swc_ecma_parser"] {
        let r = run(name, &ts_corpus());
        assert_eq!(r.valid_ok, r.valid_files, "{name}: {:#?}", r.problems);
        assert_eq!(r.score.exact, r.score.expected, "{name}: {:#?}", r.problems);
        assert!(r.score.extra.is_empty(), "{name}: {:#?}", r.score.extra);
    }
}

// ------------------------------------------------------------ templates

const ELEMENT_KINDS: &[&str] = &["element", "attr", "attr-value", "i18n-id"];

#[test]
fn biome_html_matches_elements_attrs_i18n() {
    // block-params.html is pinned separately below.
    let files: Vec<CorpusFile> = corpus("html")
        .into_iter()
        .filter(|f| !f.rel.ends_with("block-params.html"))
        .collect();
    let r = run("biome_html_parser (angular)", &files);
    for kind in ELEMENT_KINDS {
        let k = r.per_kind[*kind];
        assert_eq!(
            (k.found, k.exact, k.extra),
            (k.expected, k.expected, 0),
            "{kind}: {k:?}"
        );
    }
    // Biome leaves blocks and ICU as text; notice when that changes.
    for kind in ["block", "icu"] {
        let k = r.per_kind[kind];
        assert!(k.expected > 0);
        assert_eq!((k.found, k.extra), (0, 0), "{kind}: {k:?}");
    }
    assert!(r.score.extra.is_empty(), "{:#?}", r.score.extra);
}

#[test]
fn biome_html_reads_lt_in_block_headers_as_tags() {
    // Known gap: `@let ratio = done<total ...` gives a fake <total> element.
    // duxit's template layer must take block headers out before Biome.
    let r = run(
        "biome_html_parser (angular)",
        &only(corpus("html"), &["block-params.html"]),
    );
    assert!(
        r.score
            .extra
            .iter()
            .any(|f| f.kind == "element" && f.name == "total")
    );
}

#[test]
fn negative_fixtures_give_no_extra_facts() {
    // Markup inside comments, <textarea> raw text, <title> outside <svg>.
    let files = only(
        corpus("html"),
        &["comments.html", "svg-inline.html", "hard-syntax.html"],
    );
    let r = run("biome_html_parser (angular)", &files);
    assert!(r.score.extra.is_empty(), "{:#?}", r.score.extra);
    let files = only(corpus("html"), &["comments.html", "svg-inline.html"]);
    let r = run("tree-sitter-angular-html", &files);
    assert!(r.score.extra.is_empty(), "{:#?}", r.score.extra);
}

#[test]
fn tree_sitter_angular_html_record() {
    let r = run("tree-sitter-angular-html", &corpus("html"));
    assert_eq!(r.score.exact, r.score.expected, "{:#?}", r.problems);
    // Known gap: `@if` inside <textarea> raw text (hard-syntax.html).
    assert!(
        r.score.extra.iter().all(|f| f.line == 16),
        "{:#?}",
        r.score.extra
    );
    assert!(r.valid_files - r.valid_ok <= 1, "{:#?}", r.problems);
}

#[test]
fn swc_html_accepts_plain_html() {
    assert!(template::swc_accepts_plain_html());
}

#[test]
fn inline_templates_count_each_template_and_map_to_ts() {
    let hosts: Vec<CorpusFile> = corpus("ts")
        .into_iter()
        .filter(|f| f.expected_templates() > 0)
        .collect();
    let expected: usize = hosts.iter().map(CorpusFile::expected_templates).sum();
    assert!(expected > hosts.len(), "some host has two templates");
    let r = spike::evaluate_inline(&candidate("tree-sitter-angular-html"), &hosts);
    assert_eq!(r.templates_expected, expected);
    // The malformed host gives no AST, so its template is a failure.
    assert_eq!(r.templates_ok, expected - 1, "{:#?}", r.problems);
    assert!(
        r.problems
            .iter()
            .any(|p| p.contains("malformed.ts: 0 of 1 templates"))
    );
    assert_eq!(r.score.exact, r.score.expected, "{:#?}", r.problems);
    assert!(r.score.extra.is_empty(), "{:#?}", r.score.extra);

    let r = spike::evaluate_inline(&candidate("biome_html_parser (angular)"), &hosts);
    for kind in ELEMENT_KINDS {
        let k = r.per_kind[&format!("tpl-{kind}")];
        assert_eq!((k.exact, k.extra), (k.expected, 0), "tpl-{kind}: {k:?}");
    }
}

#[test]
fn inline_templates_without_facts_are_found_from_source() {
    let dir = temp_dir("inline");
    std::fs::write(
        dir.join("hello.component.ts"),
        "import { Component } from '@angular/core';\n\
         @Component({ selector: 'app-hello', template: `<p class=\"hi\">Hello</p>` })\n\
         export class HelloComponent {}\n",
    )
    .unwrap();
    let hosts = spike::load_corpus(&dir, "ts").unwrap();
    assert_eq!(hosts.len(), 1);
    assert!(!hosts[0].has_facts);
    let r = spike::evaluate_inline(&candidate("biome_html_parser (angular)"), &hosts);
    assert_eq!((r.templates_expected, r.templates_ok), (1, 1));
    assert_eq!(r.found_pct(), None);
}

// ------------------------------------------------------------ SCSS

#[test]
fn biome_css_matches_scss_and_recovers() {
    let r = run("biome_css_parser (scss)", &corpus("scss"));
    assert_eq!(r.valid_ok, r.valid_files, "{:#?}", r.problems);
    assert_eq!(r.score.exact, r.score.expected, "{:#?}", r.problems);
    assert_eq!(r.malformed_recovered, r.malformed_files);
    assert!(r.malformed_score.expected > 0);
    assert_eq!(r.malformed_score.found, r.malformed_score.expected);
}

#[test]
fn scss_candidates_report_no_extra_facts() {
    // Covers `@supports (hover: hover)` inside `@media`, `@import url(...)`
    // and `@container style(--x: 1)`.
    for name in [
        "raffia",
        "biome_css_parser (scss)",
        "tree-sitter-scss-modern",
    ] {
        let r = run(name, &corpus("scss"));
        assert!(r.score.extra.is_empty(), "{name}: {:#?}", r.score.extra);
    }
}
