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
///
/// The text is the *cooked* string, as Angular sees it: escapes such as
/// `\"`, `\'`, `\n`, `\u{...}` and line continuations are decoded. A map
/// gives the source offset of every byte of the text, for diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineTemplate {
    /// The raw text in the `.ts` file, between the quotes or backticks.
    pub span: Span,
    text: String,
    /// `offsets[i]` is the source offset of text byte `i`; one extra entry
    /// for the end.
    offsets: Vec<usize>,
}

impl InlineTemplate {
    /// Build from the raw source text between the delimiters.
    pub fn new(src: &str, span: Span) -> Self {
        let (text, offsets) = cook(&src[span.start..span.end], span.start);
        Self {
            span,
            text,
            offsets,
        }
    }

    /// The decoded template text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The `.ts` source offset of a byte offset in [`Self::text`].
    pub fn source_offset(&self, offset: usize) -> usize {
        self.offsets[offset.min(self.offsets.len() - 1)]
    }
}

/// Decode JavaScript string escapes. Returns the text and, for every byte
/// of it (plus the end), the offset in the source (`base` + raw offset).
/// An escape maps all its bytes to the backslash. Bad escapes stay as
/// written.
pub fn cook(raw: &str, base: usize) -> (String, Vec<usize>) {
    let mut text = String::with_capacity(raw.len());
    let mut offsets = Vec::with_capacity(raw.len() + 1);
    let push = |text: &mut String, offsets: &mut Vec<usize>, c: char, at: usize| {
        text.push(c);
        offsets.extend(std::iter::repeat_n(base + at, c.len_utf8()));
    };
    let chars: Vec<(usize, char)> = raw.char_indices().collect();
    let mut i = 0;
    while i < chars.len() {
        let (at, c) = chars[i];
        if c == '\r' && chars.get(i + 1).is_some_and(|n| n.1 == '\n') {
            // A raw CRLF in a template literal is cooked to LF.
            push(&mut text, &mut offsets, '\n', at);
            i += 2;
            continue;
        }
        if c != '\\' {
            push(&mut text, &mut offsets, c, at);
            i += 1;
            continue;
        }
        let Some(&(_, e)) = chars.get(i + 1) else {
            push(&mut text, &mut offsets, c, at);
            break;
        };
        let hex = |from: usize, n: usize| -> Option<u32> {
            let s: String = chars.get(from..from + n)?.iter().map(|x| x.1).collect();
            (s.len() == n)
                .then(|| u32::from_str_radix(&s, 16).ok())
                .flatten()
        };
        let (decoded, used): (Option<char>, usize) = match e {
            'n' => (Some('\n'), 2),
            't' => (Some('\t'), 2),
            'r' => (Some('\r'), 2),
            'b' => (Some('\u{8}'), 2),
            'f' => (Some('\u{c}'), 2),
            'v' => (Some('\u{b}'), 2),
            '0' if !chars.get(i + 2).is_some_and(|x| x.1.is_ascii_digit()) => (Some('\0'), 2),
            // Line continuation: nothing.
            '\n' | '\u{2028}' | '\u{2029}' => (None, 2),
            '\r' => (
                None,
                if chars.get(i + 2).is_some_and(|x| x.1 == '\n') {
                    3
                } else {
                    2
                },
            ),
            'x' => match hex(i + 2, 2).and_then(char::from_u32) {
                Some(ch) => (Some(ch), 4),
                None => (Some(e), 2),
            },
            'u' if chars.get(i + 2).is_some_and(|x| x.1 == '{') => {
                let close = chars[i + 3..].iter().position(|x| x.1 == '}');
                match close.and_then(|n| hex(i + 3, n).map(|v| (v, n))) {
                    Some((v, n)) if char::from_u32(v).is_some() => (char::from_u32(v), n + 4),
                    _ => (Some(e), 2),
                }
            }
            'u' => match hex(i + 2, 4) {
                Some(hi @ 0xD800..=0xDBFF)
                    if chars.get(i + 6).is_some_and(|x| x.1 == '\\')
                        && chars.get(i + 7).is_some_and(|x| x.1 == 'u') =>
                {
                    match hex(i + 8, 4) {
                        Some(lo @ 0xDC00..=0xDFFF) => (
                            char::from_u32(0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00)),
                            12,
                        ),
                        _ => (Some('\u{FFFD}'), 6),
                    }
                }
                Some(v) => (Some(char::from_u32(v).unwrap_or('\u{FFFD}')), 6),
                None => (Some(e), 2),
            },
            // `\'`, `\"`, `\\`, `\``, `\$` and any other char: itself.
            other => (Some(other), 2),
        };
        if let Some(ch) = decoded {
            push(&mut text, &mut offsets, ch, at);
        }
        i += used;
    }
    offsets.push(base + raw.len());
    (text, offsets)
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
    let mut finder = Finder {
        src,
        templates: Vec::new(),
    };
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

struct Finder<'s> {
    src: &'s str,
    templates: Vec<InlineTemplate>,
}

impl<'a> Visit<'a> for Finder<'_> {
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
            let span = Span::new(span.start as usize + 1, span.end as usize - 1);
            self.templates.push(InlineTemplate::new(self.src, span));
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
        let texts: Vec<_> = found.templates.iter().map(|t| t.text()).collect();
        assert_eq!(texts, ["<b>x</b>", "<i></i>", "<u></u>"]);
    }

    #[test]
    fn decodes_escapes_and_maps_offsets_back() {
        let src =
            "@Component({ template: \"<p>\\n</p><input type=\\\"checkbox\\\">\" })\nclass A {}\n";
        let t = &inline_templates(src).templates[0];
        assert_eq!(t.text(), "<p>\n</p><input type=\"checkbox\">");
        let input = t.text().find("<input").unwrap();
        assert_eq!(&src[t.source_offset(input)..][..6], "<input");
        let quote = t.text().find('"').unwrap();
        assert_eq!(&src[t.source_offset(quote)..][..2], "\\\"");
        assert_eq!(t.source_offset(t.text().len()), t.span.end);
    }

    #[test]
    fn cook_matches_oxc_cooked_strings() {
        let cases = [
            r#"'It\'s \x41\u0042\u{1F600}\uD83D\uDE00 \0 \q\\'"#,
            "'line \\\ncontinued'",
            "`a\\`b\\${c}\r\nd`",
            r#""bad \x4 \u12""#,
        ];
        let mut compared = 0;
        for lit in cases {
            let src = format!("x = {lit};");
            let alloc = Allocator::default();
            let ret = parse(&alloc, &src);
            let ast::Statement::ExpressionStatement(stmt) = &ret.program.body[0] else {
                panic!()
            };
            let ast::Expression::AssignmentExpression(asg) = &stmt.expression else {
                panic!()
            };
            let want: String = match &asg.right {
                ast::Expression::StringLiteral(s) => s.value.as_str().unwrap_or_default().into(),
                ast::Expression::TemplateLiteral(t) => t.quasis[0]
                    .value
                    .cooked
                    .as_ref()
                    .and_then(|c| c.as_str())
                    .unwrap_or_default()
                    .into(),
                _ => panic!(),
            };
            if ret.diagnostics.has_errors() {
                continue; // invalid escapes: oxc reports an error; we keep the text.
            }
            let (got, offsets) = cook(&lit[1..lit.len() - 1], 0);
            assert_eq!(got, want, "{lit}");
            assert_eq!(offsets.len(), got.len() + 1);
            compared += 1;
        }
        assert_eq!(compared, 3);
    }

    #[test]
    fn skips_dynamic_templates_and_other_decorators() {
        let src = "const t = 'x';\n@Component({ template: `<b>${t}</b>` })\nclass A {}\n\
                   @Directive({ template: '<i></i>' })\nclass B {}\n";
        assert!(inline_templates(src).templates.is_empty());
    }
}
