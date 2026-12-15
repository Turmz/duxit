//! Angular templates: duxit's own template AST over Biome's HTML parser.
//!
//! Biome's Angular mode parses elements, attributes and bindings, but keeps
//! control-flow blocks (`@if`, `@for`, ...), `@let` and ICU as text. It also
//! reads `<` inside a block header (`@if (a<b) {`) or `@let` as the start of
//! a tag (see `docs/spike.md`). So duxit first masks the block syntax with
//! spaces ([`mask_blocks`]): the text keeps its length and line breaks, so
//! every Biome offset is still an offset in the original source.

use crate::Span;
pub use crate::SyntaxError;
use biome_html_syntax::HtmlSyntaxKind as K;

/// Angular block keywords (after `@`).
pub const BLOCK_KEYWORDS: &[&str] = &[
    "if",
    "else",
    "for",
    "empty",
    "switch",
    "case",
    "default",
    "defer",
    "placeholder",
    "loading",
    "error",
    "let",
];

/// A parsed template.
#[derive(Debug, Default, Clone)]
pub struct Template {
    /// Elements in source order.
    pub elements: Vec<Element>,
    /// Block openers (`@if (...) {`, `@else {`, `@let x = ...;`) in source order.
    pub blocks: Vec<Block>,
    /// Syntax errors reported by the parser. The tree is still usable.
    pub errors: Vec<SyntaxError>,
}

/// An element: `<name attr ...>` or `<name ... />`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    /// The tag name as written (`input`, `app-card`, `svg:rect`).
    pub name: String,
    /// The opening tag, from `<` to `>`.
    pub span: Span,
    pub attrs: Vec<Attr>,
}

impl Element {
    /// The first attribute with this name (ASCII case-insensitive).
    pub fn attr(&self, name: &str) -> Option<&Attr> {
        self.attrs
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case(name))
    }
}

/// An attribute or binding as written: `type="checkbox"`, `[checked]="x"`,
/// `(click)="go()"`, `#ref`, `i18n-title="@@id"`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attr {
    pub name: String,
    /// The value without its quotes; `None` for a bare attribute.
    pub value: Option<String>,
    /// The whole attribute, name and value.
    pub span: Span,
}

/// A block opener.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// The keyword without `@` (`if`, `else`, `for`, `let`, ...).
    pub name: String,
    /// From `@` to the end of the header (`{`, or `;` for `@let`).
    pub span: Span,
}

/// Parse an Angular template.
pub fn parse(src: &str) -> Template {
    let (masked, blocks) = mask_blocks(src);
    let let_errors = blocks
        .iter()
        .filter(|b| b.name == "let" && !src[b.span.start..b.span.end].ends_with(';'))
        .map(|b| SyntaxError {
            message: "`@let` declaration has no closing `;`".into(),
            span: Some(b.span),
        });
    let mut errors: Vec<SyntaxError> = let_errors.collect();
    let source = biome_languages::html::HtmlFileSource::angular();
    let parse =
        biome_html_parser::parse_html(&masked, biome_html_parser::HtmlParserOptions::from(&source));
    let mut elements = Vec::new();
    for node in parse.syntax().descendants() {
        if !matches!(
            node.kind(),
            K::HTML_OPENING_ELEMENT | K::HTML_SELF_CLOSING_ELEMENT
        ) {
            continue;
        }
        let mut name = None;
        let mut attrs = Vec::new();
        for child in node.children() {
            match child.kind() {
                K::HTML_TAG_NAME | K::HTML_COMPONENT_NAME | K::HTML_MEMBER_NAME => {
                    name = Some(child.text_trimmed().to_string());
                }
                K::HTML_ATTRIBUTE_LIST => {
                    for attr in child.children() {
                        let text = attr.text_trimmed().to_string();
                        let (name, value) = split_attr(&text);
                        attrs.push(Attr {
                            name: name.to_string(),
                            value: value.map(str::to_string),
                            span: span(attr.text_trimmed_range()),
                        });
                    }
                }
                _ => {}
            }
        }
        if let Some(name) = name {
            elements.push(Element {
                name,
                span: span(node.text_trimmed_range()),
                attrs,
            });
        }
    }
    errors.extend(parse.diagnostics().iter().map(|d| SyntaxError {
        message: d.message.to_string(),
        span: d.span().map(span),
    }));
    Template {
        elements,
        blocks,
        errors,
    }
}

fn span(r: biome_rowan::TextRange) -> Span {
    Span::new(usize::from(r.start()), usize::from(r.end()))
}

fn split_attr(text: &str) -> (&str, Option<&str>) {
    match text.split_once('=') {
        Some((n, v)) => {
            let v = v.trim();
            let v = v
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .or_else(|| v.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
                .unwrap_or(v);
            (n.trim(), Some(v))
        }
        None => (text.trim(), None),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Brace {
    Block,
    Other,
}

/// Replace block syntax with spaces: block openers (`@if (...) {`,
/// `@else if (...) {`, `@for (...) {`, `@case (...) {`, `@defer (...) {`,
/// ...), their closing `}`, and whole `@let ...;` declarations. Line breaks
/// stay, so offsets and lines do not change. Comments, tags, raw-text
/// elements (`<textarea>`, `<script>`, `<style>`, `<title>` outside SVG),
/// interpolations and ICU braces are left alone.
///
/// Returns the masked text and the block openers found.
pub fn mask_blocks(src: &str) -> (String, Vec<Block>) {
    let b = src.as_bytes();
    let mut out = b.to_vec();
    let mut blocks = Vec::new();
    let mut braces: Vec<Brace> = Vec::new();
    let mut svg_depth = 0usize;
    let mut i = 0;
    while i < b.len() {
        if b[i..].starts_with(b"<!--") {
            i = find(b, i + 4, b"-->").map_or(b.len(), |e| e + 3);
        } else if b[i] == b'<' && b.get(i + 1).is_some_and(u8::is_ascii_alphabetic) {
            let name_end = scan_name(b, i + 1);
            let name = src[i + 1..name_end].to_ascii_lowercase();
            let end = tag_end(b, name_end);
            let self_closing = end >= 2 && b[end - 2] == b'/';
            i = end;
            if name == "svg" && !self_closing {
                svg_depth += 1;
            }
            let raw = matches!(name.as_str(), "textarea" | "script" | "style")
                || (name == "title" && svg_depth == 0);
            if raw && !self_closing {
                let close = format!("</{name}");
                i = find_ci(b, i, close.as_bytes()).unwrap_or(b.len());
            }
        } else if b[i] == b'<' && b.get(i + 1) == Some(&b'/') {
            let name_end = scan_name(b, i + 2);
            if src[i + 2..name_end].eq_ignore_ascii_case("svg") {
                svg_depth = svg_depth.saturating_sub(1);
            }
            i = tag_end(b, name_end);
        } else if b[i..].starts_with(b"{{") {
            i = find(b, i + 2, b"}}").map_or(i + 2, |e| e + 2);
        } else if b[i] == b'{' {
            braces.push(Brace::Other);
            i += 1;
        } else if b[i] == b'}' {
            if braces.pop() == Some(Brace::Block) {
                out[i] = b' ';
            }
            i += 1;
        } else if b[i] == b'@' && (i == 0 || !is_ident(b[i - 1])) {
            match block_opener(b, i) {
                Some((keyword, end, opens)) => {
                    blocks.push(Block {
                        name: keyword.to_string(),
                        span: Span::new(i, end),
                    });
                    blank(&mut out, i, end);
                    if opens {
                        braces.push(Brace::Block);
                    }
                    i = end;
                }
                None => i += 1,
            }
        } else {
            i += 1;
        }
    }
    // Only ASCII bytes inside whole-character ranges were replaced.
    let masked = String::from_utf8(out).expect("masking keeps UTF-8");
    (masked, blocks)
}

/// If `b[at]` (an `@`) starts a block opener, return its keyword, the end of
/// the opener and whether it opens a `{` body.
fn block_opener(b: &[u8], at: usize) -> Option<(&'static str, usize, bool)> {
    let word_end = scan_while(b, at + 1, |c| c.is_ascii_alphabetic());
    let word = std::str::from_utf8(&b[at + 1..word_end]).ok()?;
    let keyword = *BLOCK_KEYWORDS.iter().find(|k| **k == word)?;
    if b.get(word_end).is_some_and(|c| is_ident(*c)) {
        return None;
    }
    if keyword == "let" {
        // A `@let` with no `;` (or an unclosed string) is a syntax error;
        // mask only to the end of its line so the rest of the file stays.
        let end = match skip_to(b, word_end, b';') {
            Some(e) => e + 1,
            None => find(b, word_end, b"\n").unwrap_or(b.len()),
        };
        return Some((keyword, end, false));
    }
    let mut j = skip_ws(b, word_end);
    if keyword == "else" && b[j..].starts_with(b"if") && !b.get(j + 2).is_some_and(|c| is_ident(*c))
    {
        j = skip_ws(b, j + 2);
    }
    if b.get(j) == Some(&b'(') {
        j = skip_ws(b, close_paren(b, j)?);
    }
    (b.get(j) == Some(&b'{')).then_some((keyword, j + 1, true))
}

fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'$'
}

fn blank(out: &mut [u8], from: usize, to: usize) {
    for c in &mut out[from..to] {
        if *c != b'\n' && *c != b'\r' {
            *c = b' ';
        }
    }
}

fn scan_while(b: &[u8], from: usize, f: impl Fn(u8) -> bool) -> usize {
    let mut i = from;
    while i < b.len() && f(b[i]) {
        i += 1;
    }
    i
}

fn scan_name(b: &[u8], from: usize) -> usize {
    scan_while(b, from, |c| {
        !c.is_ascii_whitespace() && c != b'>' && c != b'/' && c != b'<'
    })
}

fn skip_ws(b: &[u8], from: usize) -> usize {
    scan_while(b, from, |c| c.is_ascii_whitespace())
}

/// End of a tag (after `>`), skipping quoted attribute values.
fn tag_end(b: &[u8], from: usize) -> usize {
    let mut i = from;
    while i < b.len() {
        match b[i] {
            b'>' => return i + 1,
            q @ (b'"' | b'\'') => i = find(b, i + 1, &[q]).map_or(b.len(), |e| e + 1),
            _ => i += 1,
        }
    }
    b.len()
}

/// Index after the `)` that closes the `(` at `open`, skipping strings.
fn close_paren(b: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = open;
    while i < b.len() {
        match b[i] {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            q @ (b'"' | b'\'' | b'`') => i = string_end(b, i + 1, q)?,
            _ => {}
        }
        i += 1;
    }
    None
}

/// Index of `target` at or after `from`, skipping strings.
fn skip_to(b: &[u8], from: usize, target: u8) -> Option<usize> {
    let mut i = from;
    while i < b.len() {
        match b[i] {
            c if c == target => return Some(i),
            q @ (b'"' | b'\'' | b'`') => i = string_end(b, i + 1, q)?,
            _ => {}
        }
        i += 1;
    }
    None
}

/// Index of the quote `q` that ends a string whose text starts at `from`.
/// A backslash escapes the next byte (`'It\'s'`).
fn string_end(b: &[u8], from: usize, q: u8) -> Option<usize> {
    let mut i = from;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            c if c == q => return Some(i),
            _ => i += 1,
        }
    }
    None
}

fn find(b: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    b.get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

fn find_ci(b: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    b.get(from..)?
        .windows(needle.len())
        .position(|w| w.eq_ignore_ascii_case(needle))
        .map(|p| p + from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(t: &Template) -> Vec<&str> {
        t.elements.iter().map(|e| e.name.as_str()).collect()
    }

    #[test]
    fn parses_elements_and_attributes() {
        let src = "<button (click)=\"go()\" [disabled]=\"busy\" type='submit'>Go</button>";
        let t = parse(src);
        assert!(t.errors.is_empty(), "{:?}", t.errors);
        assert_eq!(names(&t), ["button"]);
        let attrs: Vec<_> = t.elements[0]
            .attrs
            .iter()
            .map(|a| (a.name.as_str(), a.value.as_deref()))
            .collect();
        assert_eq!(
            attrs,
            [
                ("(click)", Some("go()")),
                ("[disabled]", Some("busy")),
                ("type", Some("submit"))
            ]
        );
        let type_attr = t.elements[0].attr("TYPE").unwrap();
        assert_eq!(
            &src[type_attr.span.start..type_attr.span.end],
            "type='submit'"
        );
    }

    #[test]
    fn masks_block_headers_with_lt_and_let() {
        let src = "@if (count<limit) {\n  <b>x</b>\n} @else if (a) {\n  <i></i>\n}\n\
                   @let ratio = done<total ? 1 : 0;\n<progress [value]=\"ratio\" />\n";
        let (masked, blocks) = mask_blocks(src);
        assert_eq!(masked.len(), src.len());
        assert_eq!(masked.lines().count(), src.lines().count());
        assert!(!masked.contains('@') && !masked.contains("limit") && !masked.contains('}'));
        let kw: Vec<_> = blocks.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(kw, ["if", "else", "let"]);
        let t = parse(src);
        assert!(t.errors.is_empty(), "{:?}", t.errors);
        assert_eq!(names(&t), ["b", "i", "progress"]);
    }

    #[test]
    fn leaves_icu_interpolation_attributes_and_raw_text_alone() {
        let src = "<p>{count, plural, =0 {none} other {<b>{{ n }}</b>}}</p>\n\
                   <div [@fade]=\"s\" title=\"a@if.com\"></div>\n\
                   <textarea>@if (x) { <i></i> }</textarea>\n\
                   <!-- @for (a of b) { -->\nmail me@if.dk\n";
        let (masked, blocks) = mask_blocks(src);
        assert_eq!(masked, src);
        assert!(blocks.is_empty());
        assert_eq!(names(&parse(src)), ["p", "b", "div", "textarea"]);
    }

    #[test]
    fn escaped_quotes_in_let_and_headers_do_not_mask_the_rest() {
        for src in [
            "@let label = 'It\\'s';\n<input type=\"checkbox\">",
            "@let q = \"a \\\" b\";\n<input type=\"checkbox\">",
            "@if (name === 'O\\'Hara') {\n<b></b>\n}\n<input type=\"checkbox\">",
        ] {
            let (masked, _) = mask_blocks(src);
            assert!(
                masked.contains("<input type=\"checkbox\">"),
                "{src:?} -> {masked:?}"
            );
            let t = parse(src);
            assert!(t.errors.is_empty(), "{src:?}: {:?}", t.errors);
            assert!(t.elements.iter().any(|e| e.name == "input"), "{src:?}");
        }
    }

    #[test]
    fn let_without_semicolon_masks_only_its_line() {
        let src = "@let x = 'open\n<input type=\"checkbox\">\n@let y = 1\n<b></b>";
        let t = parse(src);
        assert_eq!(names(&t), ["input", "b"]);
        let msgs: Vec<_> = t.errors.iter().map(|e| e.message.as_str()).collect();
        assert_eq!(msgs, ["`@let` declaration has no closing `;`"; 2]);
        // A multi-line `@let` with its `;` is fine.
        let t = parse("@let total = a +\n  b;\n<i></i>");
        assert!(t.errors.is_empty(), "{:?}", t.errors);
        assert_eq!(names(&t), ["i"]);
    }

    #[test]
    fn title_in_svg_is_not_raw_text() {
        let src = "<svg><title>@if (a) {<tspan></tspan>}</title></svg>";
        let (_, blocks) = mask_blocks(src);
        assert_eq!(blocks.len(), 1);
        assert_eq!(names(&parse(src)), ["svg", "title", "tspan"]);
    }

    #[test]
    fn unicode_before_a_block_keeps_offsets() {
        let src = "<p>æøå 🇩🇰</p>\n@if (ok) {<input type=\"radio\">}";
        let t = parse(src);
        let input = &t.elements[1];
        assert_eq!(
            &src[input.span.start..input.span.end],
            "<input type=\"radio\">"
        );
    }
}
