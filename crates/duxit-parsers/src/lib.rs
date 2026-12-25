//! duxit parsers: the parsers chosen in Phase 0 (see `docs/spike.md`) and
//! duxit's own layers on top of them.
//!
//! - [`typescript`]: oxc, plus inline `template:` extraction.
//! - [`template`]: Biome's HTML parser in Angular mode, behind duxit's own
//!   template AST. Block syntax is masked before Biome parses (see
//!   [`template::mask_blocks`]).
//! - [`scss`]: Biome's CSS parser in SCSS mode.

mod component;
pub mod scss;
pub mod svelte;
pub mod template;
pub mod typescript;
pub mod vue;

thread_local!(static PARSING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

/// This thread is in a parse whose panic is caught. A program's panic hook can
/// stay silent then: the panic becomes a [`SyntaxError`].
pub fn panic_is_caught() -> bool {
    PARSING.get()
}

/// Run a parse that uses Biome, which can panic on broken input such as a
/// half-typed `{#each`. One such file must not stop the check of the others.
/// `None`: it panicked.
fn catch_panic<T>(parse: impl FnOnce() -> T) -> Option<T> {
    let outer = PARSING.replace(true);
    // Safe to assert: a failed parse leaves nothing behind that is used again.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(parse));
    PARSING.set(outer);
    result.ok()
}

/// The [`SyntaxError`] message for code whose parse panicked. Nothing in it
/// was read, and the place is unknown.
pub const PARSER_CRASHED: &str = "parser crashed on this code, so it was not checked";

fn parser_crashed() -> SyntaxError {
    SyntaxError {
        message: PARSER_CRASHED.into(),
        span: None,
    }
}

/// A byte range `start..end` in the source text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    /// The same span moved `by` bytes to the right.
    pub fn shift(self, by: usize) -> Self {
        Self::new(self.start + by, self.end + by)
    }
}

/// A syntax error reported by a parser. The tree is still usable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxError {
    pub message: String,
    pub span: Option<Span>,
}
