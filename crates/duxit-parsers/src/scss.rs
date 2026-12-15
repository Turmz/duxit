//! SCSS, via Biome's CSS parser in SCSS mode. Rules arrive in Phase 3.

pub use biome_css_parser::CssParse;
pub use biome_css_syntax as syntax;

pub fn parse(src: &str) -> CssParse {
    biome_css_parser::parse_css(
        src,
        biome_languages::CssFileSource::scss(),
        Default::default(),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn scss_parses_and_recovers() {
        assert!(!super::parse("@use 'sass:math';\n.a { width: math.div(4px, 2); }\n").has_errors());
        assert!(super::parse(".a { color: var(--x;\n}\n.b { gap: 1px; }\n").has_errors());
    }
}
