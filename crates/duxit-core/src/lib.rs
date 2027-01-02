//! duxit core: project config (`duxit.json`), rule files
//! (`.duxit/rules/*.md`), the pattern engine, checks and reports.

pub use duxit_parsers::panic_is_caught;

pub mod baseline;
pub mod builtin;
pub mod checks;
pub mod config;
pub mod directives;
pub mod engine;
pub mod import;
pub mod index;
pub mod js;
pub mod lines;
pub mod pattern;
pub mod plugins;
pub mod policy;
pub mod proposal;
pub mod report;
pub mod review;
pub mod rule;
pub mod schema;
pub mod testing;

/// The duxit version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The config file name, at the project root.
pub const CONFIG_FILE: &str = "duxit.json";
/// Where project rules live, relative to the project root.
pub const RULES_DIR: &str = ".duxit/rules";

/// A duxit error: bad config, bad rule file, unreadable file. The CLI exits
/// with code 2 on these.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl Error {
    pub fn new(msg: impl Into<String>) -> Self {
        Self(msg.into())
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// `text` without the byte order mark that some Windows editors write.
pub fn no_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

/// `git` in `dir`, with the same answers in every setup.
pub fn git_command(dir: &std::path::Path) -> std::process::Command {
    let mut git = std::process::Command::new("git");
    // `diff.relative` makes paths relative to `dir`, not to the repository.
    git.current_dir(dir).args(["-c", "diff.relative=false"]);
    // In a linked worktree, git sets GIT_DIR for its hooks. In a subfolder, git
    // then takes that folder for the top of the repository.
    if std::env::var_os("GIT_WORK_TREE").is_none() {
        git.env_remove("GIT_DIR");
    }
    git
}
