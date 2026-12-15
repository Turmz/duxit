//! TypeScript, via oxc.

use crate::{Span, SyntaxError};
use oxc_ast::ast;
use oxc_ast_visit::Visit;

pub use oxc_allocator::Allocator;
pub use oxc_parser::ParserReturn;

/// Parse a `.ts` file. The tree lives in `allocator`.
pub fn parse<'a>(allocator: &'a Allocator, src: &'a str) -> ParserReturn<'a> {
    oxc_parser::Parser::new(allocator, src, oxc_span::SourceType::ts()).parse()
}

/// An inline `template:` string of an `@Component` decorator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineTemplate {
    /// The template text, between the quotes or backticks. Escapes are not
    /// processed, so a byte offset in the text plus `span.start` is the
    /// byte offset in the `.ts` file.
    pub span: Span,
}

impl InlineTemplate {
    pub fn text<'s>(&self, src: &'s str) -> &'s str {
        &src[self.span.start..self.span.end]
    }
}

/// The result of [`inline_templates`].
#[derive(Debug, Default)]
pub struct InlineTemplates {
    pub templates: Vec<InlineTemplate>,
    /// oxc reported a syntax error. The templates found are still returned,
    /// but there may be more that oxc could not see.
    pub syntax_error: Option<SyntaxError>,
}

/// Find every static inline template (`template: \`...\``, `'...'` or
/// `"..."`) in `@Component({...})` decorators. A template literal with
/// `${...}` is skipped: Angular needs a static string.
pub fn inline_templates(src: &str) -> InlineTemplates {
    let alloc = Allocator::default();
    let ret = parse(&alloc, src);
    let mut finder = Finder::default();
    finder.visit_program(&ret.program);
    InlineTemplates {
        templates: finder.templates,
        syntax_error: ret.diagnostics.first().map(|d| SyntaxError {
            message: d.message.to_string(),
            span: d
                .labels
                .first()
                .map(|l| Span::new(l.offset() as usize, (l.offset() + l.len()) as usize)),
        }),
    }
}

#[derive(Default)]
struct Finder {
    templates: Vec<InlineTemplate>,
}

impl<'a> Visit<'a> for Finder {
    fn visit_decorator(&mut self, it: &ast::Decorator<'a>) {
        let ast::Expression::CallExpression(call) = &it.expression else {
            return;
        };
        let ast::Expression::Identifier(callee) = &call.callee else {
            return;
        };
        if callee.name != "Component" {
            return;
        }
        let Some(ast::Argument::ObjectExpression(obj)) = call.arguments.first() else {
            return;
        };
        for prop in &obj.properties {
            let ast::ObjectPropertyKind::ObjectProperty(p) = prop else {
                continue;
            };
            let key = p.key.static_name();
            if !key.is_some_and(|k| k.as_js_str().as_str() == Some("template")) {
                continue;
            }
            // The span includes the delimiters; the text sits between them.
            let span = match &p.value {
                ast::Expression::TemplateLiteral(t) if t.expressions.is_empty() => t.span,
                ast::Expression::StringLiteral(s) => s.span,
                _ => continue,
            };
            self.templates.push(InlineTemplate {
                span: Span::new(span.start as usize + 1, span.end as usize - 1),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typescript_parses() {
        let alloc = Allocator::default();
        let ret = parse(&alloc, "import type { A } from 'a';\nclass B {}\n");
        assert!(!ret.diagnostics.has_errors());
        assert_eq!(ret.program.body.len(), 2);
    }

    #[test]
    fn finds_backtick_and_quoted_templates() {
        let src = "@Component({ selector: 'a', template: `<b>x</b>` })\nclass A {}\n\
                   @Component({ template: '<i></i>' })\nclass B {}\n\
                   @Component({ 'template': \"<u></u>\" })\nclass C {}\n";
        let found = inline_templates(src);
        assert_eq!(found.syntax_error, None);
        let texts: Vec<_> = found.templates.iter().map(|t| t.text(src)).collect();
        assert_eq!(texts, ["<b>x</b>", "<i></i>", "<u></u>"]);
    }

    #[test]
    fn skips_dynamic_templates_and_other_decorators() {
        let src = "const t = 'x';\n@Component({ template: `<b>${t}</b>` })\nclass A {}\n\
                   @Directive({ template: '<i></i>' })\nclass B {}\n";
        assert!(inline_templates(src).templates.is_empty());
    }
}
