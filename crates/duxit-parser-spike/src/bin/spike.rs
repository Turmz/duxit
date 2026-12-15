//! Parser spike harness. Run in release mode for real timings:
//!
//! ```sh
//! cargo run --release -p duxit-parser-spike --bin spike -- \
//!     [--iterations N] [--problems] [--corpus DIR]
//! ```
//!
//! `--iterations` defaults to 200 (the value used in `docs/spike.md`).
//! `--corpus DIR` runs on any folder, e.g. a real repo, locally only. Files
//! there have no `.facts`, so only acceptance and time are measured.

use duxit_parser_spike::spike::{self, CorpusFile, Language, Report, pct, ts};
use std::process::ExitCode;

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

/// "a/b (c%)", or "n/a" when there is nothing to measure.
fn ratio(a: usize, b: usize) -> String {
    match pct(a, b) {
        Some(p) => format!("{a}/{b} ({p:.1}%)"),
        None => "n/a".into(),
    }
}

fn ms(v: Option<f64>) -> String {
    v.map_or("n/a".into(), |v| format!("{v:.3}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let value = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
    };
    let iterations = value("--iterations")
        .and_then(|n| n.parse().ok())
        .unwrap_or(200);
    let show_problems = args.iter().any(|a| a == "--problems");
    if cfg!(debug_assertions) {
        eprintln!("warning: debug build; use --release for timings");
    }
    let root = value("--corpus")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(spike::corpus_root);

    let candidates = spike::candidates();
    for lang in [Language::TypeScript, Language::Template, Language::Scss] {
        let mut corpus = match spike::load_corpus(&root, lang.extension()) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("error: {e}");
                return ExitCode::from(2);
            }
        };
        if lang == Language::TypeScript {
            for f in &mut corpus {
                f.expected
                    .retain(|e| ts::TS_KINDS.contains(&e.kind.as_str()));
            }
        }
        let with_facts = corpus.iter().filter(|f| f.has_facts).count();
        println!(
            "\n### {} ({} files, {} with facts, {iterations} iterations)\n",
            lang.title(),
            corpus.len(),
            with_facts
        );
        println!(
            "| Candidate | Version | Valid files parsed | Malformed: error + tree | Malformed: facts kept | Facts found | Exact line:col | Extra facts | Median ms | p95 ms |"
        );
        println!("|---|---|---|---|---|---|---|---|---|---|");
        let mut reports: Vec<(String, Report)> = Vec::new();
        for c in candidates.iter().filter(|c| c.language == lang) {
            let r = spike::evaluate(c, &corpus, iterations);
            let facts = c.tree && r.files_with_facts > 0;
            let na = || "n/a".to_string();
            println!(
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                c.name,
                lock_version(c.krate),
                ratio(r.valid_ok, r.valid_files),
                if c.tree {
                    ratio(r.malformed_recovered, r.malformed_files)
                } else {
                    na()
                },
                if facts {
                    ratio(r.malformed_score.found, r.malformed_score.expected)
                } else {
                    na()
                },
                if facts {
                    ratio(r.score.found, r.score.expected)
                } else {
                    na()
                },
                if facts {
                    ratio(r.score.exact, r.score.expected)
                } else {
                    na()
                },
                if facts {
                    r.score.extra.len().to_string()
                } else {
                    na()
                },
                ms(r.median_ms()),
                ms(r.p95_ms()),
            );
            if !r.panics.is_empty() {
                println!("| ↳ {} adapter panics: {} |", c.name, r.panics.join(", "));
            }
            if c.tree {
                reports.push((c.name.to_string(), r));
            }
        }
        if lang == Language::Template {
            // Inline templates: one outcome per template; positions must map
            // back into the .ts file.
            let hosts: Vec<CorpusFile> = match spike::load_corpus(&root, "ts") {
                Ok(h) => h,
                Err(e) => {
                    eprintln!("error: {e}");
                    return ExitCode::from(2);
                }
            }
            .into_iter()
            .filter(|h| {
                if h.has_facts {
                    h.expected_templates() > 0
                } else {
                    !ts::inline_templates(&h.src).is_empty()
                }
            })
            .collect();
            println!(
                "\nInline templates in `.ts` files ({} host files), positions mapped back to the `.ts` file:\n",
                hosts.len()
            );
            println!(
                "| Candidate | Templates parsed | Facts found | Exact line:col in .ts | Extra facts |"
            );
            println!("|---|---|---|---|---|");
            for c in candidates.iter().filter(|c| c.language == lang) {
                let r = spike::evaluate_inline(c, &hosts);
                let facts = c.tree && r.files_with_facts > 0;
                let na = || "n/a".to_string();
                println!(
                    "| {} | {} | {} | {} | {} |",
                    c.name,
                    ratio(r.templates_ok, r.templates_expected),
                    if facts {
                        ratio(r.score.found, r.score.expected)
                    } else {
                        na()
                    },
                    if facts {
                        ratio(r.score.exact, r.score.expected)
                    } else {
                        na()
                    },
                    if facts {
                        r.score.extra.len().to_string()
                    } else {
                        na()
                    },
                );
                if !r.panics.is_empty() {
                    println!("| ↳ {} adapter panics: {} |", c.name, r.panics.join(", "));
                }
                if c.tree {
                    reports.push((format!("{} (inline)", c.name), r));
                }
            }
        }
        if with_facts > 0 {
            println!("\nPer fact kind (found / exact of expected, + extra; valid files):\n");
            for (name, r) in &reports {
                let kinds: Vec<String> = r
                    .per_kind
                    .iter()
                    .map(|(k, n)| {
                        format!(
                            "{k} {}/{} of {}, +{}",
                            n.found, n.exact, n.expected, n.extra
                        )
                    })
                    .collect();
                println!("- {name}: {}", kinds.join("; "));
            }
        }
        if show_problems {
            for (name, r) in &reports {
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
    ExitCode::SUCCESS
}
