//! Parser spike harness. Run in release mode for real timings:
//!
//! ```sh
//! cargo run --release -p duxit-parser-spike --bin spike -- [--iterations N] [--problems] [--corpus DIR]
//! ```

use duxit_parser_spike::spike::{self, CorpusFile, Language, Report, ts};

fn lock_version(krate: &str) -> String {
    let lock =
        std::fs::read_to_string(spike::corpus_root().join("../../Cargo.lock")).unwrap_or_default();
    let needle = format!("name = \"{krate}\"\nversion = \"");
    lock.find(&needle)
        .map(|i| {
            let rest = &lock[i + needle.len()..];
            rest[..rest.find('"').unwrap_or(0)].to_string()
        })
        .unwrap_or_else(|| "?".into())
}

fn pct_or_na(positions: bool, v: f64) -> String {
    if positions {
        format!("{v:.1}%")
    } else {
        "n/a".into()
    }
}

fn filtered(files: Vec<CorpusFile>, keep: impl Fn(&str) -> bool) -> Vec<CorpusFile> {
    files
        .into_iter()
        .map(|mut f| {
            f.expected.retain(|e| keep(&e.kind));
            f
        })
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let iterations = args
        .iter()
        .position(|a| a == "--iterations")
        .and_then(|i| args.get(i + 1))
        .and_then(|n| n.parse().ok())
        .unwrap_or(20);
    let show_problems = args.iter().any(|a| a == "--problems");
    if cfg!(debug_assertions) {
        eprintln!("warning: debug build; use --release for timings");
    }

    // `--corpus DIR` runs on any folder (e.g. a real repo, locally only).
    // Files there have no facts, so only success and time are meaningful.
    let root = args
        .iter()
        .position(|a| a == "--corpus")
        .and_then(|i| args.get(i + 1))
        .map(std::path::PathBuf::from)
        .unwrap_or_else(spike::corpus_root);
    let candidates = spike::candidates();
    for lang in [Language::TypeScript, Language::Template, Language::Scss] {
        let mut corpus = spike::load_corpus(&root, lang.extension());
        if lang == Language::TypeScript {
            corpus = filtered(corpus, |k| ts::TS_KINDS.contains(&k));
        }
        println!("\n### {} ({} files)\n", lang.title(), corpus.len());
        println!(
            "| Candidate | Version | Valid files parsed | Malformed: error + tree | Malformed: facts kept | Facts found | Exact line:col | Median ms | p95 ms |"
        );
        println!("|---|---|---|---|---|---|---|---|---|");
        let mut reports: Vec<(&str, Report)> = Vec::new();
        for c in candidates.iter().filter(|c| c.language == lang) {
            let r = spike::evaluate(c, &corpus, iterations);
            println!(
                "| {} | {} | {}/{} ({:.0}%) | {}/{} | {} | {} | {} | {:.3} | {:.3} |",
                c.name,
                lock_version(c.krate),
                r.valid_ok,
                r.valid_files,
                r.success_pct(),
                r.malformed_recovered,
                r.malformed_files,
                pct_or_na(c.positions, r.malformed_found_pct()),
                pct_or_na(c.positions, r.found_pct()),
                pct_or_na(c.positions, r.exact_pct()),
                r.median_ms(),
                r.p95_ms(),
            );
            reports.push((c.name, r));
        }
        if lang == Language::Template {
            // Inline templates: positions must map back into the .ts file.
            let inline: Vec<CorpusFile> =
                filtered(spike::load_corpus(&root, "ts"), |k| k.starts_with("tpl-"))
                    .into_iter()
                    .filter(|f| !f.expected.is_empty() && !f.expect_error)
                    .map(|mut f| {
                        f.expect_error = false;
                        f
                    })
                    .collect();
            println!(
                "\nInline templates in `.ts` files ({} files), positions mapped back to the `.ts` file:\n",
                inline.len()
            );
            println!("| Candidate | Templates parsed | Facts found | Exact line:col in .ts |");
            println!("|---|---|---|---|");
            for c in candidates.iter().filter(|c| c.language == lang) {
                let r = spike::evaluate(c, &inline, 0);
                println!(
                    "| {} | {}/{} | {} | {} |",
                    c.name,
                    r.valid_ok,
                    r.valid_files,
                    pct_or_na(c.positions, r.found_pct()),
                    pct_or_na(c.positions, r.exact_pct())
                );
                reports.push((c.name, r));
            }
        }
        println!("\nPer fact kind (found / exact of expected, valid files):\n");
        for (name, r) in reports.iter().filter(|(n, _)| !n.starts_with("markup_fmt")) {
            let kinds: Vec<String> = r
                .per_kind
                .iter()
                .map(|(k, (n, found, exact))| format!("{k} {found}/{exact} of {n}"))
                .collect();
            println!("- {name}: {}", kinds.join(", "));
        }
        if show_problems {
            for (name, r) in reports.iter().filter(|(n, _)| !n.starts_with("markup_fmt")) {
                println!(
                    "\n<details><summary>{name}: {} problems</summary>\n",
                    r.problems.len()
                );
                for p in &r.problems {
                    println!("    {p}");
                }
                println!("\n</details>");
            }
        }
    }
}
