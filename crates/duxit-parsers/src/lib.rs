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
