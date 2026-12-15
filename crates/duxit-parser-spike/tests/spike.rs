//! Checks for the Phase 0 spike: the corpus is complete, the harness logic is
//! right, and the recommended parsers keep the results in `docs/spike.md`.

use duxit_parser_spike::spike::{self, Candidate, CorpusFile, Fact, LineIndex, Report, compare};

fn candidate(name: &str) -> Candidate {
    spike::candidates()
        .into_iter()
        .find(|c| c.name == name)
        .expect("candidate exists")
}

fn corpus(ext: &str) -> Vec<CorpusFile> {
    spike::load_corpus(&spike::corpus_root(), ext)
}

fn run(name: &str, files: &[CorpusFile]) -> Report {
    spike::evaluate(&candidate(name), files, 0)
}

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
fn compare_separates_missing_and_wrong_position() {
    let expected = vec![
        Fact::new("element", "a", (1, 1)),
        Fact::new("element", "b", (2, 1)),
    ];
    let actual = vec![
        Fact::new("element", "a", (1, 1)),
        Fact::new("element", "b", (2, 5)),
    ];
    let s = compare(&expected, &actual, None);
    assert_eq!((s.expected, s.found, s.exact), (2, 2, 1));
    let s = compare(&expected, &actual[..1], None);
    assert_eq!((s.found, s.missing.len()), (1, 1));
}

#[test]
fn oxc_finds_every_ts_fact() {
    let mut files = corpus("ts");
    for f in &mut files {
        f.expected
            .retain(|e| spike::ts::TS_KINDS.contains(&e.kind.as_str()));
    }
    let r = run("oxc_parser", &files);
    assert_eq!(r.valid_ok, r.valid_files, "{:#?}", r.problems);
    assert_eq!(r.score.exact, r.score.expected, "{:#?}", r.problems);
}

#[test]
fn tree_sitter_angular_html_matches_templates() {
    let r = run("tree-sitter-angular-html", &corpus("html"));
    assert_eq!(r.score.exact, r.score.expected, "{:#?}", r.problems);
    // Known gap, see docs/spike.md: `@if` inside <textarea> raw text.
    assert!(r.valid_files - r.valid_ok <= 1, "{:#?}", r.problems);
}

#[test]
fn inline_templates_map_back_to_ts_positions() {
    let mut files: Vec<CorpusFile> = corpus("ts")
        .into_iter()
        .filter(|f| !f.expect_error)
        .collect();
    for f in &mut files {
        f.expected.retain(|e| e.kind.starts_with("tpl-"));
    }
    files.retain(|f| !f.expected.is_empty());
    assert!(files.len() >= 5);
    let r = run("tree-sitter-angular-html", &files);
    assert_eq!(r.score.exact, r.score.expected, "{:#?}", r.problems);
}

#[test]
fn biome_css_matches_scss_and_recovers() {
    let r = run("biome_css_parser (scss)", &corpus("scss"));
    assert_eq!(r.valid_ok, r.valid_files, "{:#?}", r.problems);
    assert_eq!(r.score.exact, r.score.expected, "{:#?}", r.problems);
    assert_eq!(r.malformed_recovered, r.malformed_files);
}

#[test]
fn every_candidate_runs_without_panic() {
    for c in spike::candidates() {
        let files = corpus(c.language.extension());
        let r = spike::evaluate(&c, &files, 1);
        assert_eq!(r.files, files.len(), "{}", c.name);
        assert_eq!(r.times.len(), files.len(), "{}", c.name);
    }
}
