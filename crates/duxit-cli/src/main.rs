//! duxit command line.
//!
//! Exit codes: 0 = nothing blocks, 1 = blocking problems (or failing rule
//! tests), 2 = duxit error (bad config, rule file or baseline, bad
//! arguments, unreadable folder).

mod agent;
mod lsp;
mod mcp;
mod paths;
mod terminal;

use clap::{Parser, Subcommand, ValueEnum};
use duxit_core::baseline::{BASELINE_FILE, Baseline};
use duxit_core::engine::{Project, find_root};
use duxit_core::policy::Phase;
use duxit_core::proposal::{self, PROPOSALS_DIR};
use duxit_core::report::{self, plural};
use duxit_core::{CONFIG_FILE, Error, RULES_DIR, config, testing};
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "duxit",
    version,
    about = "Fast code checks for JavaScript, TypeScript, Angular, React, Vue, Svelte, CSS and SCSS"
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
        /// Interactive terminals use pretty output. Pipes, CI and edit/done phases use text.
        #[arg(long, value_enum)]
        format: Option<Format>,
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
        /// Also check the files changed in git: commits not pushed yet,
        /// staged and unstaged changes, and untracked files.
        #[arg(long)]
        changed: bool,
    },
    /// Record every current problem in .duxit/baseline.json. In strict mode,
    /// recorded problems stay warnings; new ones block.
    Baseline,
    /// Create duxit.json and .duxit/rules/ in the current folder. With
    /// `--agent`, also install project hooks for the selected client.
    Init {
        #[arg(long, value_enum)]
        agent: Option<Agent>,
        /// Register the read-only Duxit server in the project's .mcp.json.
        #[arg(long)]
        mcp: bool,
    },
    /// Run as an agent hook: read the hook's JSON on stdin, answer on stdout.
    Hook {
        #[arg(value_enum)]
        agent: Agent,
    },
    /// Test a rule file and, if its fixtures pass, save it as a proposal in
    /// .duxit/proposals/. Agents use this instead of editing rules.
    Propose {
        /// The rule file (Markdown with front matter, check and fixtures).
        file: PathBuf,
    },
    /// Move a proposal into .duxit/rules/. For a person at a terminal.
    Accept {
        /// The proposal id (`duxit propose` prints it). Omit to list them.
        id: Option<String>,
    },
    /// Experimental: turn an OpenPurpose export into rule proposals. Reads a
    /// local file only. A person accepts each proposal.
    Import {
        /// The exported JSON file.
        file: PathBuf,
        /// `<organization>/<project>` or `<project>` in OpenPurpose. Default: `project` in
        /// the .openpurpose.json beside duxit.json.
        #[arg(long)]
        project: Option<String>,
    },
    /// Print a rule's text, severity and options.
    Explain {
        /// The rule id, for example duxit/img-alt.
        rule: String,
    },
    /// Run a Language Server on stdin/stdout, for editors (VS Code, Neovim,
    /// Helix): problems as you type, safe fixes as quick fixes.
    Lsp,
    /// Run an MCP server on stdin/stdout, for AI agents: the rules for a
    /// file, a rule's text, and a check of (unsaved) text.
    Mcp {
        /// Allow agents to create new rule proposals for human review.
        #[arg(long)]
        allow_proposals: bool,
    },
    /// Run every rule's `fail` and `pass` fixtures.
    TestRules {
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Agent {
    /// Claude Code.
    Claude,
    /// OpenAI Codex project hooks.
    Codex,
    /// Gemini CLI project hooks.
    Gemini,
    /// Cursor project hooks.
    Cursor,
    /// GitHub Copilot project hooks.
    Copilot,
    /// Google Antigravity CLI project hooks.
    Antigravity,
    /// Windsurf Cascade workspace hooks.
    Windsurf,
    /// Cline workspace hooks.
    Cline,
    /// OpenCode project plugin.
    #[value(name = "opencode")]
    OpenCode,
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    /// Compact diagnostics with rule explanations.
    Text,
    /// Group findings by file, with links and color on supported terminals.
    Pretty,
    Json,
    /// GitHub Actions annotations: problems show on the PR's changed lines.
    Github,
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
    // Before any other thread starts, so nothing can race with this.
    let print = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // `print!` panics when it cannot write.
        if let Some(why) = info
            .payload_as_str()
            .filter(|m| m.starts_with("failed printing to stdout"))
        {
            // The reader stopped early, as in `duxit check | head`: end like
            // other commands do (128 + SIGPIPE). 109 and 232 are for Windows.
            if ["(os error 32)", "(os error 109)", "(os error 232)"]
                .iter()
                .any(|code| why.ends_with(code))
            {
                std::process::exit(141);
            }
            eprintln!("duxit: {why}");
            std::process::exit(2);
        }
        if !duxit_core::panic_is_caught() {
            print(info);
        }
    }));
    // The parsers use the stack for each nested tag, block or bracket. The
    // system's default (1 MB on Windows, 8 MB elsewhere) overflows on deeply
    // nested files, and a crash cannot tell an agent hook to stop a push.
    // Only the pages that a file needs are used, but the whole size counts for
    // a limit on address space (`ulimit -v`): leave most of that for the heap.
    let size = address_space().map_or(512 << 20, |limit| (limit / 4).min(512 << 20));
    match std::thread::Builder::new().stack_size(size).spawn(run) {
        // The panic was printed. 101 is its usual exit code.
        Ok(thread) => thread.join().unwrap_or(ExitCode::from(101)),
        Err(_) => run(),
    }
}

/// The limit on address space in bytes. Only Linux has this file.
fn address_space() -> Option<usize> {
    let limits = std::fs::read_to_string("/proc/self/limits").ok()?;
    let line = limits
        .lines()
        .find_map(|l| l.strip_prefix("Max address space"))?;
    line.split_whitespace().next()?.parse().ok()
}

fn run() -> ExitCode {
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
            changed,
        } => check(
            &cwd,
            &paths,
            format.unwrap_or_else(|| terminal::default_format(phase.into())),
            phase.into(),
            cap,
            fix,
            changed,
        ),
        Command::Baseline => baseline(&cwd),
        Command::Init { agent, mcp } => init(&cwd, agent, mcp),
        // A hook error must not block the agent: exit 1 is a non-blocking
        // hook error in Claude Code; exit 2 would block.
        Command::Hook { agent } => {
            return match agent::hook(agent) {
                Ok(out) if agent == Agent::Windsurf => agent::windsurf::respond(out),
                Ok(out) => {
                    if let Some(v) = out {
                        println!("{v}");
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("duxit: {e}");
                    ExitCode::from(1)
                }
            };
        }
        Command::Propose { file } => propose(&cwd, &file),
        Command::Import { file, project } => import(&cwd, &file, project),
        Command::Accept { id } => accept(&cwd, id.as_deref()),
        Command::Explain { rule } => explain(&cwd, &rule),
        Command::TestRules { format } => test_rules(&cwd, format),
        Command::Lsp => {
            waiting("an editor", "Your editor starts this command itself.");
            lsp::run().map(|()| 0)
        }
        Command::Mcp { allow_proposals } => {
            waiting(
                "an MCP client",
                "Your agent starts this command itself. For Claude Code, run `duxit init --mcp`.",
            );
            mcp::run(allow_proposals).map(|()| 0)
        }
    };
    match result {
        Ok(code) => ExitCode::from(code),
        Err(e) => fail(e),
    }
}

/// Tells a person who starts a server by hand why it looks stuck. Clients
/// use a pipe, so they never see it.
fn waiting(client: &str, hint: &str) {
    if std::io::stdin().is_terminal() {
        eprintln!("duxit: waiting for {client}. {hint} Press Ctrl-C to stop.");
    }
}

/// Experimental features can change in any release (docs/compatibility.md).
fn experimental(feature: &str) -> String {
    format!(
        "{feature} is experimental and can change in any release; see \
         https://github.com/Turmz/duxit/blob/master/docs/compatibility.md#experimental-features"
    )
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
    if project.config.plugins.iter().any(|p| p == "@duxit/unslop") {
        eprintln!("duxit: note: {}", experimental("@duxit/unslop"));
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
    changed: bool,
) -> Result<u8, Error> {
    let mut project = load(cwd)?;
    project.load_baseline()?;
    let mut paths = paths.to_vec();
    if changed {
        paths.extend(agent::changed_files(&project.root)?);
    }
    // Nothing to check still reports (rule or config changes included); an
    // empty list would mean "the whole project" to `Project::files`.
    let files = if changed && paths.is_empty() {
        Vec::new()
    } else {
        project.files(&paths, cwd)?
    };
    let mut outcome = project.check_files(&files, Some(phase))?;
    if fix {
        let (fixes, changed, stale) = project.apply_fixes(&outcome)?;
        for rel in &stale {
            eprintln!("duxit: note: {rel} changed during the check; not fixed (run again)");
        }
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
    // Rule, config and hook changes are listed so a reviewer sees them: an
    // agent could have made them by getting around the hooks.
    if phase != Phase::Edit {
        // Not fatal: the check itself still ran. But say why the list is missing.
        match agent::protected_changes(&project.root) {
            Ok(list) => outcome.protected_changes = list,
            Err(e) => eprintln!("duxit: note: cannot list rule and config changes: {e}"),
        }
    }
    let list = outcome.protected_changes.join(", ");
    match format {
        Format::Pretty => {
            let ui = terminal::Terminal::new(&project.root, cwd);
            print!("{}", ui.report(&outcome, &rules, cap));
            if !list.is_empty() && std::env::var_os("GITHUB_ACTIONS").is_some() {
                print!("{}", paths::github_warning(&outcome.protected_changes));
            }
        }
        Format::Text => {
            let show = paths::shower(&project.root, cwd, terminal::automation(phase));
            print!("{}", report::text_with(&outcome, &rules, cap, &show));
            if !list.is_empty() {
                // From the current folder, like the problems; the GitHub
                // annotation below keeps root-relative paths.
                let shown: Vec<String> =
                    outcome.protected_changes.iter().map(|p| show(p)).collect();
                println!(
                    "Changed in this branch, for a person to review: {}",
                    shown.join(", ")
                );
                if std::env::var_os("GITHUB_ACTIONS").is_some() {
                    print!("{}", paths::github_warning(&outcome.protected_changes));
                }
            }
        }
        Format::Json => print!("{}", report::json(&outcome, &rules, cap)),
        Format::Github => {
            print!("{}", paths::github(&outcome, &project.root, cwd));
            if !list.is_empty() {
                print!("{}", paths::github_warning(&outcome.protected_changes));
            }
        }
    }
    Ok(if outcome.blocking() > 0 { 1 } else { 0 })
}

fn baseline(cwd: &Path) -> Result<u8, Error> {
    let project = load(cwd)?;
    let files = project.files(&[], cwd)?;
    // No phase and no old baseline (a broken one is rebuilt): rule
    // severities, and suppressed problems are not recorded.
    let outcome = project.check_files(&files, None)?;
    let missing: Vec<_> = outcome
        .problems
        .iter()
        .filter(|p| p.rule == duxit_core::builtin::MISSING_INPUT_RULE)
        .collect();
    if !missing.is_empty() {
        for p in missing {
            eprintln!(
                "{}:1:1  {}  {}\n  {}",
                p.path, p.severity, p.rule, p.message
            );
        }
        return Err(Error::new(
            "baseline unchanged because required inputs are missing",
        ));
    }
    if !outcome.crashed.is_empty() {
        return Err(Error::new(format!(
            "baseline unchanged because the parser crashed on {}: fix that code first",
            outcome.crashed.join(", ")
        )));
    }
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

fn init(cwd: &Path, agent: Option<Agent>, mcp: bool) -> Result<u8, Error> {
    if agent.is_none() && !mcp {
        create_project(cwd)?;
        return Ok(0);
    }
    // Install integrations at the existing project root, even from a subfolder.
    let project = find_root(cwd).ok();
    let root = project.as_deref().unwrap_or(cwd);
    let codex = if matches!(agent, Some(Agent::Codex)) {
        Some(agent::codex::prepare(root)?)
    } else {
        None
    };
    let opencode = if matches!(agent, Some(Agent::OpenCode)) {
        Some(agent::opencode::prepare(root)?)
    } else {
        None
    };
    let cline = if matches!(agent, Some(Agent::Cline)) {
        Some(agent::cline::prepare(root)?)
    } else {
        None
    };
    let windsurf = if matches!(agent, Some(Agent::Windsurf)) {
        Some(agent::windsurf::prepare(root)?)
    } else {
        None
    };
    let agy = if matches!(agent, Some(Agent::Antigravity)) {
        Some(agent::antigravity::prepare(root)?)
    } else {
        None
    };
    let copilot = if matches!(agent, Some(Agent::Copilot)) {
        Some(agent::copilot::prepare(root)?)
    } else {
        None
    };
    let cursor = if matches!(agent, Some(Agent::Cursor)) {
        Some(agent::cursor::prepare(root)?)
    } else {
        None
    };
    let gemini = if matches!(agent, Some(Agent::Gemini)) {
        Some(agent::gemini::prepare(root)?)
    } else {
        None
    };
    let claude = if matches!(agent, Some(Agent::Claude)) {
        Some(agent::prepare_claude_hooks(root)?)
    } else {
        None
    };
    let server = if mcp { agent::prepare_mcp(root)? } else { None };
    if project.is_none() {
        create_project(root)?;
    }
    if let Some(settings) = server {
        agent::install_mcp(root, &settings)?;
        println!("Added the read-only Duxit server to .mcp.json.");
        if settings.needs_path {
            println!("The MCP client needs duxit on its PATH.");
        }
    } else if mcp {
        println!("Kept the existing duxit server in .mcp.json.");
    }
    if let Some(setup) = codex {
        if setup.install(root)? {
            println!(
                "Added Codex hooks to .codex/hooks.json. They run `{}`.",
                setup.command
            );
        } else {
            println!("Duxit hooks are already in .codex/hooks.json.");
        }
        println!("Open the trusted project in Codex and review the hooks with /hooks before use.");
        if mcp {
            println!(
                "The separate .mcp.json is for compatible clients. Codex uses config.toml for MCP."
            );
        }
    }
    if let Some(setup) = opencode {
        if setup.install(root)? {
            println!("Installed .opencode/plugins/duxit.js.");
        } else {
            println!("Duxit is already in .opencode/plugins/duxit.js.");
        }
        println!(
            "Review the plugin before opening the project in OpenCode. Restart OpenCode to load it."
        );
    }
    if let Some(setup) = cline {
        if setup.install(root)? {
            println!("Installed Cline PreToolUse and PostToolUse in .clinerules/hooks/.");
        } else {
            println!("Duxit hooks are already in .clinerules/hooks/.");
        }
        println!("Review both scripts before enabling Hooks in Cline. Start a new task.");
    }
    if let Some(setup) = windsurf {
        if setup.install(root)? {
            println!(
                "Added Windsurf Cascade hooks to {}. They run `{}`.",
                setup.file, setup.command
            );
        } else {
            println!("Duxit hooks are already in {}.", setup.file);
        }
        println!(
            "Review the hooks and reload the editor window. Cascade cannot enforce a stop check."
        );
    }
    if let Some(setup) = agy {
        if setup.install(root)? {
            println!(
                "Added Antigravity CLI hooks to .agents/hooks.json. They run `{}`.",
                setup.command
            );
        } else {
            println!("Duxit hooks are already in .agents/hooks.json.");
        }
        println!("Review the hooks before trusting the workspace. Start a new agy session.");
        eprintln!("duxit: note: {}", experimental("Antigravity CLI support"));
    }
    if let Some(setup) = copilot {
        if setup.install(root)? {
            println!(
                "Added GitHub Copilot hooks to .github/hooks/duxit.json. They run `{}`.",
                setup.command
            );
        } else {
            println!("Duxit hooks are already in .github/hooks/duxit.json.");
        }
        println!("Review the hooks before trusting the repository. Start a new Copilot session.");
    }
    if let Some(setup) = cursor {
        if setup.install(root)? {
            println!(
                "Added Cursor hooks to .cursor/hooks.json. They run `{}`.",
                setup.command
            );
        } else {
            println!("Duxit hooks are already in .cursor/hooks.json.");
        }
        println!("Review the hooks in Cursor Settings > Hooks before trusting this workspace.");
        if mcp {
            println!(
                "Cursor uses .cursor/mcp.json. The separate .mcp.json is for compatible clients."
            );
        }
    }
    if let Some(setup) = gemini {
        if setup.install(root)? {
            println!(
                "Added Gemini CLI hooks to .gemini/settings.json. They run `{}`.",
                setup.command
            );
        } else {
            println!("Duxit hooks are already in .gemini/settings.json.");
        }
        println!(
            "Open the trusted project in Gemini CLI and review the hooks with /hooks before use."
        );
        if mcp {
            println!(
                "The separate .mcp.json is for compatible clients. Gemini CLI uses mcpServers in .gemini/settings.json."
            );
        }
    }
    if let Some(settings) = claude {
        if let Some(settings) = settings {
            agent::install_claude_hooks(root, &settings)?;
            let command = agent::hook_command(root);
            println!("Added duxit hooks to .claude/settings.json. They run `{command}`.");
            if command == agent::HOOK_COMMAND {
                println!("duxit is not in node_modules here, so it must be on your PATH.");
            }
        } else {
            println!("The duxit hooks are in .claude/settings.json already.");
        }
    }
    Ok(0)
}

/// Does a `package.json` here, or above for a workspace, list `@angular/core`?
fn uses_angular(cwd: &Path) -> bool {
    cwd.ancestors().any(|dir| {
        let package = std::fs::read_to_string(dir.join("package.json")).unwrap_or_default();
        let package: serde_json::Value =
            serde_json::from_str(duxit_core::no_bom(&package)).unwrap_or_default();
        ["dependencies", "devDependencies", "peerDependencies"]
            .iter()
            .any(|kind| !package[kind]["@angular/core"].is_null())
    })
}

fn create_project(cwd: &Path) -> Result<(), Error> {
    let config = cwd.join(CONFIG_FILE);
    if config.exists() {
        return Err(Error::new(format!("{} already exists", config.display())));
    }
    // Check our own template before writing it.
    let text = config::init_config(uses_angular(cwd));
    config::Config::parse(&text, CONFIG_FILE)?;
    let rules = cwd.join(RULES_DIR);
    std::fs::create_dir_all(&rules).map_err(|e| Error::new(format!("{}: {e}", rules.display())))?;
    std::fs::write(&config, text).map_err(|e| Error::new(format!("{}: {e}", config.display())))?;
    println!("Created {CONFIG_FILE} and {RULES_DIR}/.");
    Ok(())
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
        // Rule tests have no file positions to annotate.
        Format::Text | Format::Pretty | Format::Github => {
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

fn propose(cwd: &Path, file: &Path) -> Result<u8, Error> {
    let root = find_root(cwd)?;
    let path = cwd.join(file);
    let text = std::fs::read_to_string(&path)
        .map_err(|e| Error::new(format!("{}: {e}", file.display())))?;
    let (id, test) = proposal::propose(&root, &text, &file.display().to_string())?;
    if !test.ok() {
        println!("Not proposed: the fixtures of {} fail.", test.rule);
        for f in &test.failures {
            println!("  {f}");
        }
        return Ok(1);
    }
    println!(
        "Proposed {} as {PROPOSALS_DIR}/{id}.md ({}, {}).",
        test.rule,
        plural(test.fail_fixtures, "fail fixture"),
        plural(test.pass_fixtures, "pass fixture")
    );
    println!("Tell the person. They accept it with: duxit accept {id}");
    Ok(0)
}

fn import(cwd: &Path, file: &Path, project: Option<String>) -> Result<u8, Error> {
    use duxit_core::import::{Outcome, openpurpose};
    eprintln!("duxit: note: {}", experimental("`duxit import`"));
    let root = find_root(cwd)?;
    let read = |path: &Path| {
        std::fs::read_to_string(path).map_err(|e| Error::new(format!("{}: {e}", path.display())))
    };
    // OpenPurpose's own file in a repository: `{"project": "org/slug"}`.
    let identity = root.join(".openpurpose.json");
    let project = match project {
        None if identity.is_file() => {
            let value: serde_json::Value = serde_json::from_str(&read(&identity)?)
                .map_err(|e| Error::new(format!("{}: {e}", identity.display())))?;
            value["project"].as_str().map(String::from)
        }
        project => project,
    };
    let import = openpurpose(&root, &read(&cwd.join(file))?, project.as_deref())
        .map_err(|e| Error::new(terminal::clean(&proposal::visible(&e.to_string()))))?;
    let (mut saved, mut refused) = (0, 0);
    for r in &import.rules {
        // The export can hold escape codes and new lines.
        let show = |text: &str| terminal::clean(&proposal::visible(text));
        let rule = show(&r.rule);
        let review = format!("Review: duxit accept {}", proposal::proposal_id(&rule));
        match &r.outcome {
            Outcome::Proposed => println!("{rule}: proposed. {review}"),
            Outcome::Update => println!(
                "{rule}: proposed. It differs from the active rule, and accepting it replaces that rule. {review}"
            ),
            Outcome::Unchanged => println!("{rule}: unchanged"),
            Outcome::Refused(why) => println!("{rule}: not imported: {}", show(why)),
        }
        if matches!(r.outcome, Outcome::Proposed | Outcome::Update) {
            saved += 1;
            for note in &r.notes {
                println!("  {}", show(note));
            }
        }
        refused += usize::from(matches!(r.outcome, Outcome::Refused(_)));
    }
    println!(
        "{}: {saved} proposed, {} unchanged, {refused} not imported. {} without a check.",
        plural(import.rules.len(), "rule"),
        import.rules.len() - saved - refused,
        plural(import.guidance, "guideline"),
    );
    Ok(if refused > 0 { 1 } else { 0 })
}

fn accept(cwd: &Path, id: Option<&str>) -> Result<u8, Error> {
    let root = find_root(cwd)?;
    let Some(id) = id else {
        let ids = proposal::pending(&root)?;
        if ids.is_empty() {
            println!("No proposals in {PROPOSALS_DIR}/.");
        }
        for id in ids {
            println!("{id}");
        }
        return Ok(0);
    };
    // Agents run commands without a terminal; the agent hook also refuses
    // this command (decision 7).
    if !std::io::stdin().is_terminal() {
        return Err(Error::new(
            "`duxit accept` must be run by a person at a terminal",
        ));
    }
    // Show the rule as it is now: what is accepted is what the person read.
    let text = proposal::read(&root, id)?;
    println!("{}", proposal::visible(text.trim_end()));
    print!("\nAccept this rule into {RULES_DIR}/? [y/N] ");
    std::io::Write::flush(&mut std::io::stdout()).ok();
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer).ok();
    if !matches!(answer.trim(), "y" | "Y" | "yes") {
        println!("Not accepted.");
        return Ok(1);
    }
    let to = proposal::accept(&root, id, &text)?;
    let rel = to.strip_prefix(&root).unwrap_or(&to);
    println!("Accepted {id} into {}.", rel.display());
    Ok(0)
}

fn explain(cwd: &Path, id: &str) -> Result<u8, Error> {
    let project = load(cwd)?;
    print!("{}", explain_text(&project, id)?);
    Ok(0)
}

/// What `duxit explain` prints: the rule's text, options and source.
pub fn explain_text(project: &Project, id: &str) -> Result<String, Error> {
    if let Some(r) = project.rules.iter().find(|r| r.rule.id == id) {
        let mut out = format!(
            "{}  ({})\n\n{}\n",
            r.rule.id,
            r.severity.as_str(),
            r.rule.prose.trim_end()
        );
        if !r.options.is_empty() {
            let options = serde_json::to_string(&r.options).expect("serializes");
            out.push_str(&format!("\nOptions: {options}\n"));
        }
        if let Some(p) = &r.rule.path {
            let p = p.strip_prefix(&project.root).unwrap_or(p);
            let p = p.to_string_lossy().replace('\\', "/");
            out.push_str(&format!("Source: {p}\n"));
        }
        return Ok(out);
    }
    match report::rule_info(project).get(id) {
        Some(info) => Ok(format!("{id}\n\n{}\n", info.why)),
        None => {
            let hint = duxit_core::plugins::hint(id);
            Err(Error::new(if hint.is_empty() {
                format!("no rule `{id}` is loaded (it may be off in {CONFIG_FILE})")
            } else if project.known.contains(id) {
                format!("rule `{id}` is off in {CONFIG_FILE}")
            } else {
                format!("rule `{id}` is not loaded{hint}")
            }))
        }
    }
}
