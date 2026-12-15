//! duxit parsers: thin entry points for the parsers chosen in Phase 0
//! (see `docs/spike.md`). Phase 1 builds the template layer and the facts
//! layer on top of these.

/// TypeScript, via oxc.
pub mod typescript {
    pub use oxc_allocator::Allocator;
    pub use oxc_parser::ParserReturn;

    /// Parse a `.ts` file. The tree lives in `allocator`.
    pub fn parse<'a>(allocator: &'a Allocator, src: &'a str) -> ParserReturn<'a> {
        oxc_parser::Parser::new(allocator, src, oxc_span::SourceType::ts()).parse()
    }
}

/// Angular templates, via Biome's HTML parser in Angular mode. Blocks
/// (`@if`, `@for`, ...) and ICU stay text there; duxit adds them in Phase 1.
pub mod template {
    pub use biome_html_parser::HtmlParse;
    pub use biome_html_syntax as syntax;

    pub fn parse(src: &str) -> HtmlParse {
        let source = biome_languages::html::HtmlFileSource::angular();
        biome_html_parser::parse_html(src, biome_html_parser::HtmlParserOptions::from(&source))
    }
}

/// SCSS, via Biome's CSS parser in SCSS mode.
pub mod scss {
    pub use biome_css_parser::CssParse;
    pub use biome_css_syntax as syntax;

    pub fn parse(src: &str) -> CssParse {
        biome_css_parser::parse_css(
            src,
            biome_languages::CssFileSource::scss(),
            Default::default(),
        )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn typescript_parses() {
        let alloc = super::typescript::Allocator::default();
        let ret = super::typescript::parse(&alloc, "import type { A } from 'a';\nclass B {}\n");
        assert!(!ret.diagnostics.has_errors());
        assert_eq!(ret.program.body.len(), 2);
    }

    #[test]
    fn template_parses_angular_bindings() {
        let parse =
            super::template::parse("<button (click)=\"go()\" [disabled]=\"busy\">Go</button>");
        assert!(!parse.has_errors());
    }

    #[test]
    fn scss_parses_and_recovers() {
        assert!(
            !super::scss::parse("@use 'sass:math';\n.a { width: math.div(4px, 2); }\n")
                .has_errors()
        );
        assert!(super::scss::parse(".a { color: var(--x;\n}\n.b { gap: 1px; }\n").has_errors());
    }
}
