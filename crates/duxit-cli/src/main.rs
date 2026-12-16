//! duxit command line.
//!
//! Exit codes: 0 = nothing blocks, 1 = blocking problems (or failing rule
//! tests), 2 = duxit error (bad config, rule file or baseline, bad
//! arguments, unreadable folder).

use clap::{Parser, Subcommand, ValueEnum};
use duxit_core::baseline::{BASELINE_FILE, Baseline};
use duxit_core::engine::{Project, find_root};
use duxit_core::policy::Phase;
use duxit_core::report::{self, plural};
use duxit_core::{CONFIG_FILE, Error, RULES_DIR, config, testing};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "duxit",
    version,
    about = "Fast code checks for TypeScript, Angular templates and SCSS"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check files. With no paths, check the whole project.
    Check {
        /// Files or folders to check (relative to the current folder).
        paths: Vec<PathBuf>,
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
        /// Where the run happens. `edit` only advises; `done`, `push` and
        /// `ci` block in strict mode.
        #[arg(long, value_enum, default_value_t = PhaseArg::Ci)]
        phase: PhaseArg,
        /// Show at most this many problems (0 = all). Default: `cap` in
        /// duxit.json, else 5.
        #[arg(long)]
        cap: Option<usize>,
        /// Apply safe fixes (rules with `fix: safe`, such as px → rem), then
        /// check again and report what is left.
        #[arg(long)]
        fix: bool,
    },
    /// Record every current problem in .duxit/baseline.json. In strict mode,
    /// recorded problems stay warnings; new ones block.
    Baseline,
    /// Create duxit.json and .duxit/rules/ in the current folder.
    Init,
    /// Run every rule's `fail` and `pass` fixtures.
    TestRules {
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Text,
    Json,
}

#[derive(Clone, Copy, ValueEnum)]
enum PhaseArg {
    Edit,
    Done,
    Push,
    Ci,
}

impl From<PhaseArg> for Phase {
    fn from(p: PhaseArg) -> Self {
        match p {
            PhaseArg::Edit => Phase::Edit,
            PhaseArg::Done => Phase::Done,
            PhaseArg::Push => Phase::Push,
            PhaseArg::Ci => Phase::Ci,
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let cwd = match std::env::current_dir() {
        Ok(d) => d,
        Err(e) => return fail(Error::new(format!("current folder: {e}"))),
    };
    let result = match cli.command {
        Command::Check {
            paths,
            format,
            phase,
            cap,
            fix,
        } => check(&cwd, &paths, format, phase.into(), cap, fix),
        Command::Baseline => baseline(&cwd),
        Command::Init => init(&cwd),
        Command::TestRules { format } => test_rules(&cwd, format),
    };
    match result {
        Ok(code) => ExitCode::from(code),
        Err(e) => fail(e),
    }
}

fn fail(e: Error) -> ExitCode {
    eprintln!("duxit: {e}");
    ExitCode::from(2)
}

fn load(cwd: &Path) -> Result<Project, Error> {
    let root = find_root(cwd)?;
    let project = Project::load(&root)?;
    for note in &project.notes {
        eprintln!("duxit: note: {note}");
    }
    Ok(project)
}

fn check(
    cwd: &Path,
    paths: &[PathBuf],
    format: Format,
    phase: Phase,
    cap: Option<usize>,
    fix: bool,
) -> Result<u8, Error> {
    let mut project = load(cwd)?;
    project.load_baseline()?;
    let files = project.files(paths, cwd)?;
    let mut outcome = project.check_files(&files, Some(phase))?;
    if fix {
        let (fixes, changed) = project.apply_fixes(&outcome)?;
        eprintln!(
            "duxit: fixed {} in {}.",
            plural(fixes, "problem"),
            plural(changed, "file")
        );
        if fixes > 0 {
            outcome = project.check_files(&files, Some(phase))?;
        }
    }
    let cap = cap.unwrap_or(project.config.cap as usize);
    let rules = report::rule_info(&project);
    print!(
        "{}",
        match format {
            Format::Text => report::text(&outcome, &rules, cap),
            Format::Json => report::json(&outcome, &rules, cap),
        }
    );
    Ok(if outcome.blocking() > 0 { 1 } else { 0 })
}

fn baseline(cwd: &Path) -> Result<u8, Error> {
    let project = load(cwd)?;
    let files = project.files(&[], cwd)?;
    // No phase and no old baseline (a broken one is rebuilt): rule
    // severities, and suppressed problems are not recorded.
    let outcome = project.check_files(&files, None)?;
    let b = Baseline::from_problems(&outcome.problems);
    b.write(&project.root)?;
    println!(
        "Recorded {} in {} entries in {BASELINE_FILE} ({}).",
        plural(b.problems.iter().map(|e| e.count).sum(), "problem"),
        b.problems.len(),
        plural(outcome.files, "file")
    );
    let skipped = outcome.problems.len() - b.problems.iter().map(|e| e.count).sum::<usize>();
    if skipped > 0 {
        eprintln!(
            "duxit: note: {} not recorded: fix invalid `duxit-ignore` comments instead.",
            plural(skipped, "problem")
        );
    }
    Ok(0)
}

fn init(cwd: &Path) -> Result<u8, Error> {
    let config = cwd.join(CONFIG_FILE);
    if config.exists() {
        return Err(Error::new(format!("{} already exists", config.display())));
    }
    // Check our own template before writing it.
    config::Config::parse(config::INIT_CONFIG, CONFIG_FILE)?;
    let rules = cwd.join(RULES_DIR);
    std::fs::create_dir_all(&rules).map_err(|e| Error::new(format!("{}: {e}", rules.display())))?;
    std::fs::write(&config, config::INIT_CONFIG)
        .map_err(|e| Error::new(format!("{}: {e}", config.display())))?;
    // The index cache is local, like a build folder.
    let ignore = cwd.join(".duxit/.gitignore");
    if !ignore.exists() {
        std::fs::write(&ignore, "cache/\n")
            .map_err(|e| Error::new(format!("{}: {e}", ignore.display())))?;
    }
    println!("Created {CONFIG_FILE} and {RULES_DIR}/.");
    Ok(0)
}

fn test_rules(cwd: &Path, format: Format) -> Result<u8, Error> {
    let root = find_root(cwd)?;
    // A bad duxit.json is a duxit error here too, even though fixtures
    // ignore its settings.
    config::Config::load(&root.join(CONFIG_FILE))?;
    let results = testing::test_project(&root)?;
    let failed = results.iter().filter(|r| !r.ok()).count();
    match format {
        Format::Json => {
            let v = serde_json::json!({
                "rules": results,
                "summary": { "rules": results.len(), "failed": failed },
            });
            println!("{}", serde_json::to_string_pretty(&v).expect("serializes"));
        }
        Format::Text => {
            for r in &results {
                if r.ok() {
                    println!(
                        "ok    {}  ({}, {})",
                        r.rule,
                        plural(r.fail_fixtures, "fail fixture"),
                        plural(r.pass_fixtures, "pass fixture")
                    );
                } else {
                    println!("FAIL  {}  ({})", r.rule, r.path);
                    for f in &r.failures {
                        println!("      {f}");
                    }
                }
            }
            if results.is_empty() {
                println!("No rules in {RULES_DIR}/.");
            } else if failed == 0 {
                println!("All {} passed.", plural(results.len(), "rule"));
            } else {
                println!("{failed} of {} failed.", plural(results.len(), "rule"));
            }
        }
    }
    Ok(if failed > 0 { 1 } else { 0 })
}
