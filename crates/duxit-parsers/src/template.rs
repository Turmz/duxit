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
    /// Angular expressions, without pipes: interpolations (`{{ x }}`), bound
    /// attribute values (`[a]="x"`, `(click)="go()"`, `*ngIf="x"`), block
    /// conditions (`@if (x)`, `@for (a of x; ...)`, `@switch`, `@case`) and
    /// `@let` values. Microsyntax keeps only its main expression.
    pub expressions: Vec<Span>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Names {
    Html,
    Exact,
    Vue,
}

/// Native input types that can bring up a keyboard on focus.
pub fn text_input_type(kind: &str) -> bool {
    !matches!(
        kind.to_ascii_lowercase().as_str(),
        "button"
            | "checkbox"
            | "color"
            | "file"
            | "hidden"
            | "image"
            | "radio"
            | "range"
            | "reset"
            | "submit"
    )
}

/// An element: `<name attr ...>` or `<name ... />`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    /// JSX and Vue names distinguish components from native tags (Input vs input).
    pub names: Names,
    /// The tag name as written (`input`, `app-card`, `svg:rect`).
    pub name: String,
    /// The opening tag, from `<` to `>`.
    pub span: Span,
    /// Source start of the directly enclosing element's opening tag.
    pub parent_start: Option<usize>,
    /// Independent JSX roots and fragments have their own sibling lists.
    pub jsx_group: Option<usize>,
    pub empty: bool,
    pub attrs: Vec<Attr>,
}

impl Element {
    /// Match a tag or attribute name using the source language's casing.
    pub fn name_matches(&self, actual: &str, expected: &str) -> bool {
        actual == expected
            || match self.names {
                Names::Html => actual.eq_ignore_ascii_case(expected),
                Names::Exact => false,
                Names::Vue => crate::vue::equivalent(actual, expected),
            }
    }

    /// The first attribute with this name.
    pub fn attr(&self, name: &str) -> Option<&Attr> {
        self.attrs.iter().find(|a| self.name_matches(&a.name, name))
    }
}

/// An attribute or binding as written: `type="checkbox"`, `[checked]="x"`,
/// `(click)="go()"`, `#ref`, `i18n-title="@@id"`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attr {
    pub name: String,
    /// The value without its quotes; `None` for a bare attribute.
    pub value: Option<String>,
    /// JSX boolean literal, distinct from a string like `"false"`.
    pub boolean: Option<bool>,
    /// A literal fontSize in a JSX style object, with numeric values in px.
    pub jsx_font_size: Option<String>,
    /// The whole attribute, name and value.
    pub span: Span,
    /// The value without its quotes.
    pub value_span: Option<Span>,
}

/// A block opener.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// The keyword without `@` (`if`, `else`, `for`, `let`, ...).
    pub name: String,
    /// From `@` to the end of the header (`{`, or `;` for `@let`).
    pub span: Span,
}

/// Read an HTML opening tag without interpreting framework expressions.
pub(crate) fn opening_tag(node: &biome_html_syntax::HtmlSyntaxNode, src: &str) -> Option<Element> {
    let mut name = None;
    let mut attrs = Vec::new();
    for child in node.children() {
        match child.kind() {
            K::HTML_TAG_NAME | K::HTML_COMPONENT_NAME | K::HTML_MEMBER_NAME => {
                name = Some(child.text_trimmed().to_string());
            }
            K::HTML_ATTRIBUTE_LIST => {
                for attr in child.children() {
                    let range = span(attr.text_trimmed_range());
                    // The source, not the parsed text: `parse` masks some names.
                    let text = src.get(range.start..range.end).unwrap_or_default();
                    let (name, value) = split_attr(text);
                    // The value is the end of the attribute, before any quote.
                    let value_span = value.map(|v| {
                        let quoted = text.ends_with(['"', '\'']) && text.len() > v.len();
                        let end = range.end - usize::from(quoted);
                        Span::new(end - v.len(), end)
                    });
                    attrs.push(Attr {
                        name: name.to_string(),
                        value: value.map(str::to_string),
                        boolean: None,
                        jsx_font_size: None,
                        span: range,
                        value_span,
                    });
                }
            }
            _ => {}
        }
    }
    // Whitespace is a text node for :empty, even when the parser attaches
    // it as trivia. Only comments can occur between the tags of an empty node.
    let empty = node.kind() == K::HTML_SELF_CLOSING_ELEMENT
        || node.parent().is_none_or(|parent| {
            let Some(close) = parent
                .children()
                .find(|c| c.kind() == K::HTML_CLOSING_ELEMENT)
            else {
                return parent
                    .children()
                    .find(|n| n.kind() == K::HTML_ELEMENT_LIST)
                    .is_none_or(|list| list.children().next().is_none());
            };
            let start = span(node.text_trimmed_range()).end;
            let end = span(close.text_trimmed_range()).start;
            let Some(mut body) = src.get(start..end) else {
                return false;
            };
            while let Some(comment) = body.strip_prefix("<!--") {
                let Some((_, rest)) = comment.split_once("-->") else {
                    return false;
                };
                body = rest;
            }
            body.is_empty()
        });
    Some(Element {
        empty,
        jsx_group: None,
        parent_start: node
            .ancestors()
            .find(|a| a.kind() == K::HTML_ELEMENT_LIST)
            .and_then(|list| list.parent())
            .filter(|parent| parent.kind() == K::HTML_ELEMENT)
            .and_then(|parent| {
                parent
                    .children()
                    .find(|n| n.kind() == K::HTML_OPENING_ELEMENT)
            })
            .map(|opening| span(opening.text_trimmed_range()).start),
        names: Names::Html,
        name: name?,
        span: span(node.text_trimmed_range()),
        attrs,
    })
}

/// Parse an HTML file: a page, an Angular template or a server-side template.
pub fn parse(src: &str) -> Template {
    parse_as(src, false)
}

/// Parse a template that only Angular reads.
pub fn parse_component(src: &str) -> Template {
    parse_as(src, true)
}

fn parse_as(src: &str, angular: bool) -> Template {
    crate::catch_panic(|| parse_inner(src, angular)).unwrap_or_else(|| Template {
        errors: vec![crate::parser_crashed()],
        ..Default::default()
    })
}

fn parse_inner(src: &str, angular: bool) -> Template {
    let html_only = if angular {
        None
    } else {
        without_template_code(src)
    };
    let html_only = html_only.as_deref().unwrap_or(src);
    let (masked, blocks, interpolations) = mask(html_only);
    let mut expressions = interpolations;
    let let_errors = blocks
        .iter()
        .filter(|b| b.name == "let" && !src[b.span.start..b.span.end].ends_with(';'))
        .map(|b| SyntaxError {
            message: "`@let` declaration has no closing `;`".into(),
            span: Some(b.span),
        });
    let mut errors: Vec<SyntaxError> = let_errors.collect();
    let source = biome_languages::html::HtmlFileSource::angular();
    let html = |text: &str| {
        let options = biome_html_parser::HtmlParserOptions::from(&source);
        biome_html_parser::parse_html(text, options)
    };
    let mut parse = html(&masked);
    // HTML allows `<li>a<li>b`, but Biome wants every closing tag.
    let mut closed = src.to_owned();
    let mut added = Vec::new();
    if parse.has_errors() {
        let tags = implied_closing_tags(&masked, html_only, &blocks, angular);
        let full = html(&tags.insert(&masked));
        if full.diagnostics().len() < parse.diagnostics().len() {
            parse = full;
            closed = tags.insert(src);
            added = tags.offsets();
        }
    }
    let back = |s: Span| Span::new(original(&added, s.start), original(&added, s.end));
    let mut elements = Vec::new();
    for node in parse.syntax().descendants() {
        if !matches!(
            node.kind(),
            K::HTML_OPENING_ELEMENT | K::HTML_SELF_CLOSING_ELEMENT
        ) {
            continue;
        }
        if let Some(mut el) = opening_tag(&node, &closed) {
            el.span = back(el.span);
            el.parent_start = el.parent_start.map(|p| original(&added, p));
            for attr in &mut el.attrs {
                attr.span = back(attr.span);
                attr.value_span = attr.value_span.map(back);
            }
            for attr in &el.attrs {
                if let Some(v) = attr.value_span {
                    attr_expressions(html_only, &attr.name, v, &mut expressions);
                }
            }
            elements.push(el);
        }
    }
    errors.extend(parse.diagnostics().iter().map(|d| SyntaxError {
        message: d.message.to_string(),
        span: d.span().map(|r| back(span(r))),
    }));
    for b in &blocks {
        let bytes = src.as_bytes();
        let (from, to) = (b.span.start, b.span.end);
        let found = match b.name.as_str() {
            // An unterminated `@let` is a syntax error: no expression.
            "let" => src[from..to]
                .strip_suffix(';')
                .and_then(|head| head.find('='))
                .map(|eq| expression(bytes, from + eq + 1, to - 1, Shape::Plain)),
            "if" | "else" | "switch" | "case" | "for" => {
                let open = src[from..to].find('(').map(|p| from + p);
                open.and_then(|o| close_paren(bytes, o).map(|c| (o + 1, c - 1)))
                    .map(|(s, e)| {
                        let shape = if b.name == "for" {
                            Shape::ForOf
                        } else {
                            Shape::Main
                        };
                        expression(bytes, s, e, shape)
                    })
            }
            _ => None,
        };
        expressions.extend(found.filter(|s| s.start < s.end));
    }
    expressions.sort();
    Template {
        elements,
        blocks,
        errors,
        expressions,
    }
}

/// Blank what a server-side template language (Liquid, Jinja, Twig, Go,
/// Handlebars) reads: front matter, `{% ... %}`, `{{ ... }}` and `{# ... #}`.
/// `None`: the file is not such a template, and `{{ ... }}` is Angular.
fn without_template_code(src: &str) -> Option<String> {
    let b = src.as_bytes();
    let front = front_matter_end(src);
    if front == 0 && !src.contains("{%") && !src.split("{{").skip(1).any(server_side) {
        return None;
    }
    let mut out = b.to_vec();
    blank(&mut out, 0, front);
    let mut i = front;
    // With no closing mark ahead, do not look for it again: a long line can
    // have many `{#`.
    let mut missing: Vec<&[u8]> = vec![b""];
    while let Some(open) = find(b, i, b"{") {
        let close: &[u8] = match b.get(open + 1) {
            Some(b'%') => b"%}",
            Some(b'{') => b"}}",
            Some(b'#') => b"#}",
            _ => b"",
        };
        let end = (!missing.contains(&close))
            .then(|| find(b, open + 2, close))
            .flatten();
        let Some(end) = end else {
            if !missing.contains(&close) {
                missing.push(close);
            }
            i = open + 1;
            continue;
        };
        let mut end = end + 2;
        // `{{{ raw }}}` in Handlebars.
        if b[open..].starts_with(b"{{{") && b.get(end) == Some(&b'}') {
            end += 1;
        }
        // Not HTML, but a comment or an example to show.
        let tag = src[open + 2..end].trim_start_matches(['-', ' ']);
        for name in ["comment", "highlight"] {
            let last = if name == "comment" {
                b"endcomment".as_slice()
            } else {
                b"endhighlight"
            };
            if close == b"%}"
                && tag.split([' ', '-', '%']).next() == Some(name)
                && !missing.contains(&last)
            {
                match find(b, end, last).and_then(|at| find(b, at, b"%}")) {
                    Some(at) => end = at + 2,
                    None => missing.push(last),
                }
            }
        }
        blank(&mut out, open, end);
        if matches!(b[..open], [.., b'<'] | [.., b'<', b'/']) {
            // `<{{ tag }}>` needs a name. One letter: `</{{tag}}>` can have
            // other spaces.
            out[open] = b'x';
        } else if in_unquoted_value(&out[..open]) {
            // `href=/{{ slug }}/` is one value.
            for c in out[open..end].iter_mut().filter(|c| **c == b' ') {
                *c = b'x';
            }
        }
        i = end;
    }
    // Only whole characters were replaced: a change starts and ends at ASCII.
    Some(String::from_utf8(out).expect("masking keeps UTF-8"))
}

/// Can Angular not read the interpolation that starts with this text? So it
/// is Go or Handlebars. `{{ end }}` and `{{- x }}` alone are valid in both.
fn server_side(code: &str) -> bool {
    let code = code.strip_prefix('-').unwrap_or(code);
    let word = code.trim_start();
    code.starts_with(['#', '/', '>'])
        || word.starts_with("if ")
        || word
            .strip_prefix('.')
            .is_some_and(|w| w.starts_with(|c: char| c.is_ascii_alphabetic()))
        || ["range", "with", "define", "block", "template", "partial"]
            .iter()
            .filter_map(|w| word.strip_prefix(w)?.strip_prefix(' '))
            .any(|rest| rest.starts_with(['.', '"', '$']))
}

/// Does `b` end in an attribute value without quotes?
fn in_unquoted_value(b: &[u8]) -> bool {
    // The limit keeps a long line with many `{{` fast.
    b.iter()
        .rev()
        .take(512)
        .take_while(|c| !c.is_ascii_whitespace() && !b"\"'<>".contains(c))
        .any(|c| *c == b'=')
}

/// The end of the front matter of Jekyll, Hugo and similar tools: a first
/// line `---`, up to the next one. 0 if there is none.
fn front_matter_end(src: &str) -> usize {
    let fence = |line: &str| line.trim_end() == "---";
    let mut lines = src.split_inclusive('\n');
    // A byte order mark can come first.
    let first = lines.next();
    let Some(first) = first.filter(|l| fence(l.trim_start_matches('\u{feff}'))) else {
        return 0;
    };
    let mut end = first.len();
    for line in lines {
        end += line.len();
        if fence(line) {
            return end;
        }
    }
    0
}

/// Changes that make implied closing tags explicit: at this offset, replace
/// this many bytes with this text. In source order.
struct Tags(Vec<(usize, usize, String)>);

impl Tags {
    fn insert(&self, src: &str) -> String {
        let mut out = String::with_capacity(src.len());
        let mut at = 0;
        for (from, len, text) in &self.0 {
            out.push_str(&src[at..*from]);
            out.push_str(text);
            at = from + len;
        }
        out + &src[at..]
    }

    fn offsets(&self) -> Vec<Added> {
        let mut shift = 0;
        let mut out = Vec::with_capacity(self.0.len());
        for (from, len, text) in &self.0 {
            let start = from + shift;
            shift += text.len() - len;
            out.push(Added {
                start,
                end: start + text.len(),
                source: from + len,
            });
        }
        out
    }
}

/// A change in the text that [`Tags::insert`] made.
struct Added {
    /// Where the added text starts and ends there.
    start: usize,
    end: usize,
    /// The offset in the source.
    source: usize,
}

/// The source offset of `at`, an offset in the text with the changes.
fn original(added: &[Added], at: usize) -> usize {
    match added[..added.partition_point(|a| a.start < at)].last() {
        None => at,
        Some(a) if at < a.end => a.source,
        Some(a) => at - a.end + a.source,
    }
}

/// Find the closing tags that HTML lets an author leave out, by the rules in
/// <https://html.spec.whatwg.org/multipage/syntax.html#optional-tags>.
///
/// `blocks` are the Angular blocks that `masked` has no more; `src` still has
/// their `}`. `angular`: only what Angular's compiler accepts.
fn implied_closing_tags(masked: &str, src: &str, blocks: &[Block], angular: bool) -> Tags {
    // More open elements in a row that need no closing tag are not real code.
    const DEPTH: usize = 32;
    // A block in `open`: no tag in it closes an element outside it.
    const BLOCK: &str = "{";
    let b = masked.as_bytes();
    let ends = |name: &str| ends_by_itself(&name.to_ascii_lowercase(), angular);
    let mut tags = Tags(Vec::new());
    // Names as written: the parser wants the same in the closing tag.
    let mut open: Vec<&str> = Vec::new();
    // Close the elements from index `from`.
    let close = |open: &mut Vec<&str>, from: usize, at: usize, tags: &mut Tags| {
        for name in open.drain(from..).rev() {
            tags.0.push((at, 0, format!("</{name}>")));
        }
    };
    let mut blocks = blocks.iter().filter(|b| b.name != "let").peekable();
    let mut i = 0;
    while i < b.len() {
        if let Some(block) = blocks.next_if(|block| block.span.start <= i) {
            open.push(BLOCK);
            i = i.max(block.span.end);
        } else if src.as_bytes()[i] == b'}' && b[i] == b' ' {
            let skip = open.iter().rev().take_while(|o| ends(o)).count();
            let from = open.len() - skip;
            close(&mut open, from, i, &mut tags);
            // With an unclosed `<div>` in the block, leave the error to the parser.
            if let Some(at) = open.iter().rposition(|o| *o == BLOCK) {
                open.truncate(at);
            }
            i += 1;
        } else if b[i..].starts_with(b"<!--") {
            i = find(b, i + 4, b"-->").map_or(b.len(), |e| e + 3);
        } else if b[i] == b'<' && b.get(i + 1).is_some_and(u8::is_ascii_alphabetic) {
            let name_end = scan_name(b, i + 1);
            let written = &masked[i + 1..name_end];
            let name = written.to_ascii_lowercase();
            let end = tag_end(b, name_end);
            let ended = open
                .iter()
                .map(|o| o.to_ascii_lowercase())
                .enumerate()
                .rev()
                .take(DEPTH)
                .take_while(|(_, o)| ends_by_itself(o, angular) || ends_before(o, &name, angular))
                .filter(|(_, o)| ends_before(o, &name, angular))
                .last();
            if let Some((from, _)) = ended {
                close(&mut open, from, i, &mut tags);
            }
            i = end;
            if b[end - 1] == b'>' && b[end - 2] != b'/' && !VOID.contains(&name.as_str()) {
                if matches!(name.as_str(), "textarea" | "script" | "style" | "title") {
                    let text = format!("</{name}");
                    i = find_ci(b, i, text.as_bytes()).unwrap_or(b.len());
                }
                open.push(written);
            }
        } else if b[i] == b'<' && b.get(i + 1) == Some(&b'/') {
            let name_end = scan_name(b, i + 2);
            let name = &masked[i + 2..name_end];
            let end = tag_end(b, name_end);
            let skip = open
                .iter()
                .rev()
                .take(DEPTH)
                .take_while(|o| !o.eq_ignore_ascii_case(name) && ends(o))
                .count();
            let at = open.len() - skip;
            if at > 0 && open[at - 1].eq_ignore_ascii_case(name) {
                close(&mut open, at, i, &mut tags);
                open.pop();
            } else if !angular
                && ["html", "head", "body"]
                    .iter()
                    .any(|n| n.eq_ignore_ascii_case(name))
            {
                // Their opening tags are optional too.
                tags.0.push((i, end - i, " ".repeat(end - i)));
            }
            i = end;
        } else {
            i += 1;
        }
    }
    let rest = open.iter().rev().take_while(|o| ends(o)).count();
    let from = open.len() - rest;
    close(&mut open, from, b.len(), &mut tags);
    tags
}

const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

/// Can the closing tag of this element be left out before the end of its
/// parent? Angular's compiler has a shorter list than HTML.
fn ends_by_itself(name: &str, angular: bool) -> bool {
    if angular
        && matches!(
            name,
            "html" | "head" | "body" | "dt" | "colgroup" | "caption" | "thead"
        )
    {
        return false;
    }
    matches!(
        name,
        "html"
            | "head"
            | "body"
            | "li"
            | "dt"
            | "dd"
            | "p"
            | "rt"
            | "rp"
            | "optgroup"
            | "option"
            | "colgroup"
            | "caption"
            | "thead"
            | "tbody"
            | "tfoot"
            | "tr"
            | "td"
            | "th"
    )
}

/// Does the opening tag `next` end the element `open`?
fn ends_before(open: &str, next: &str, angular: bool) -> bool {
    match open {
        "head" | "caption" | "colgroup" if angular => false,
        "head" => next == "body",
        "li" => next == "li",
        "dt" | "dd" => matches!(next, "dt" | "dd"),
        "rt" | "rp" => matches!(next, "rt" | "rp"),
        "option" => matches!(next, "option" | "optgroup" | "hr"),
        "optgroup" => matches!(next, "optgroup" | "hr"),
        "caption" | "colgroup" => {
            matches!(next, "colgroup" | "thead" | "tbody" | "tfoot" | "tr")
        }
        "thead" | "tbody" | "tfoot" => matches!(next, "thead" | "tbody" | "tfoot"),
        "tr" => matches!(next, "tr" | "thead" | "tbody" | "tfoot"),
        "td" | "th" => matches!(next, "td" | "th" | "tr" | "thead" | "tbody" | "tfoot"),
        "p" => matches!(
            next,
            "address"
                | "article"
                | "aside"
                | "blockquote"
                | "details"
                | "dialog"
                | "div"
                | "dl"
                | "fieldset"
                | "figcaption"
                | "figure"
                | "footer"
                | "form"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "h5"
                | "h6"
                | "header"
                | "hgroup"
                | "hr"
                | "main"
                | "menu"
                | "nav"
                | "ol"
                | "p"
                | "pre"
                | "search"
                | "section"
                | "table"
                | "ul"
        ),
        _ => false,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    /// The whole text is one expression.
    Plain,
    /// The expression ends at the first `;` (`@if (x; as y)`, `*ngIf`).
    Main,
    /// `item of items; ...`: the expression after `of`.
    ForOf,
}

/// The expressions in an attribute value at `value`.
fn attr_expressions(src: &str, name: &str, value: Span, out: &mut Vec<Span>) {
    let b = src.as_bytes();
    let shape = if name.starts_with('[')
        || name.starts_with('(')
        || name.starts_with("bind-")
        || name.starts_with("on-")
    {
        Some(Shape::Plain)
    } else if name.starts_with('*') {
        Some(if src[value.start..value.end].contains(" of ") {
            Shape::ForOf
        } else {
            Shape::Main
        })
    } else {
        None
    };
    match shape {
        Some(shape) => out.push(expression(b, value.start, value.end, shape)),
        None => {
            // `title="Hi {{ name }}"`
            let mut i = value.start;
            while let Some(open) = find(&b[..value.end], i, b"{{") {
                let Some(close) = find(&b[..value.end], open + 2, b"}}") else {
                    break;
                };
                out.push(expression(b, open + 2, close, Shape::Plain));
                i = close + 2;
            }
        }
    }
}

/// The span of the expression in `b[start..end]` of the given shape, with
/// pipes (`| date: 'short'`) and outer whitespace removed.
fn expression(b: &[u8], start: usize, end: usize, shape: Shape) -> Span {
    let mut start = start;
    let mut end = end;
    if shape == Shape::ForOf {
        // `let item of items` / `item of items`: skip to after ` of `.
        if let Some(of) = find(&b[..end], start, b" of ") {
            start = of + 4;
        }
    }
    // Cut at a top-level `;` (microsyntax) or `|` (a pipe; `||` is "or").
    let mut depth = 0usize;
    let mut i = start;
    while i < end {
        match b[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            q @ (b'"' | b'\'' | b'`') => match string_end(b, i + 1, q) {
                Some(e) if e < end => i = e,
                _ => break,
            },
            b';' if depth == 0 && shape != Shape::Plain => {
                end = i;
                break;
            }
            b'|' if depth == 0 => {
                if b.get(i + 1) == Some(&b'|') {
                    i += 1;
                } else {
                    end = i;
                    break;
                }
            }
            _ => {}
        }
        i += 1;
    }
    while start < end && b[start].is_ascii_whitespace() {
        start += 1;
    }
    while end > start && b[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    Span::new(start, end)
}

pub(crate) fn span(r: biome_rowan::TextRange) -> Span {
    Span::new(usize::from(r.start()), usize::from(r.end()))
}

fn split_attr(text: &str) -> (&str, Option<&str>) {
    // `[class.data-[state=open]:p-2]` has a `=` in its name.
    let name_end = match text.as_bytes().first() {
        Some(b'[') => binding_name_end(text.as_bytes(), 0).unwrap_or(0),
        _ => 0,
    };
    match text[name_end..].find('=') {
        Some(eq) => {
            let (n, v) = text.split_at(name_end + eq);
            let v = v[1..].trim();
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
    let (masked, blocks, _) = mask(src);
    (masked, blocks)
}

/// [`mask_blocks`], plus the expressions of the interpolations in text.
fn mask(src: &str) -> (String, Vec<Block>, Vec<Span>) {
    let b = src.as_bytes();
    let mut interpolations = Vec::new();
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
            mask_binding_names(b, &mut out, name_end, end);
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
        } else if is_text(b, i) {
            out[i] = b'_';
            i += 1;
        } else if b[i..].starts_with(b"{{") {
            match find(b, i + 2, b"}}") {
                Some(e) => {
                    interpolations.push(expression(b, i + 2, e, Shape::Plain));
                    i = e + 2;
                }
                None => i += 2,
            }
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
    (masked, blocks, interpolations)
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

/// Biome stops a binding name at characters such as `/`, `=` or a nested
/// `[`, but Angular accepts Tailwind classes such as `[class.w-1/2]` and
/// `[class.data-[state=open]:p-2]`. Mask those inside `[...]` names in the
/// tag `b[from..to]`; names are read from the original source.
fn mask_binding_names(b: &[u8], out: &mut [u8], from: usize, to: usize) {
    let mut i = from;
    while i < to {
        match b[i] {
            q @ (b'"' | b'\'') => i = find(b, i + 1, &[q]).map_or(to, |e| e + 1),
            b'[' if b[i - 1].is_ascii_whitespace() => {
                let end = binding_name_end(b, i).unwrap_or(i + 1);
                for c in out[i..end].iter_mut().skip(1).rev().skip(1) {
                    if !is_ident(*c) && !b"-.:@!".contains(c) {
                        *c = b'_';
                    }
                }
                i = end;
            }
            _ => i += 1,
        }
    }
}

/// Index after the `]` that closes the `[` at `open`. As in Angular, a name
/// can hold any character but a line break before that. The length limit
/// keeps a long line with many unclosed `[` fast.
fn binding_name_end(b: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (i, c) in b.iter().enumerate().skip(open).take(512) {
        match c {
            b'[' => depth += 1,
            b']' if depth == 1 => return Some(i + 1),
            b']' => depth -= 1,
            b'\n' | b'\r' => return None,
            _ => {}
        }
    }
    None
}

fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'$'
}

/// A `<` that starts no tag, as in `Safari < 18`. Browsers, Angular and Vue
/// show it as text.
pub(crate) fn is_text(b: &[u8], i: usize) -> bool {
    b[i] == b'<'
        && b.get(i + 1)
            .is_some_and(|c| !c.is_ascii_alphabetic() && !b"/!?".contains(c))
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

pub(crate) fn scan_name(b: &[u8], from: usize) -> usize {
    scan_while(b, from, |c| {
        !c.is_ascii_whitespace() && c != b'>' && c != b'/' && c != b'<'
    })
}

fn skip_ws(b: &[u8], from: usize) -> usize {
    scan_while(b, from, |c| c.is_ascii_whitespace())
}

/// End of a tag (after `>`), skipping quoted attribute values and `[...]`
/// binding names.
pub(crate) fn tag_end(b: &[u8], from: usize) -> usize {
    let mut i = from;
    while i < b.len() {
        match b[i] {
            b'>' => return i + 1,
            q @ (b'"' | b'\'') => i = find(b, i + 1, &[q]).map_or(b.len(), |e| e + 1),
            b'[' if b[i - 1].is_ascii_whitespace() => {
                i = binding_name_end(b, i).unwrap_or(i + 1);
            }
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
pub(crate) fn string_end(b: &[u8], from: usize, q: u8) -> Option<usize> {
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

pub(crate) fn find(b: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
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

    #[test]
    fn implied_closing_tags_are_no_error() {
        let src = "<!doctype html>\n<title>é</title>\n</head>\n<ul class=\"a\">\n<li>é<li [b]=\"c()\"><p>x<p>y\n</ul>\n\
                   <table><tr><td>1<th>2<tr><td>3</table><p>To<p>\n<div (click)=\"d()\"></div>\n\
                   <select><option>a<option>b</select><dl><dt>a<dd>b</dl></body>";
        let t = parse(src);
        assert!(t.errors.is_empty(), "{:?}", t.errors);
        for el in &t.elements {
            assert!(src[el.span.start..].starts_with(&format!("<{}", el.name)));
            assert!(src[..el.span.end].ends_with('>'), "{el:?}");
        }
        let texts: Vec<_> = t.expressions.iter().map(|s| &src[s.start..s.end]).collect();
        assert_eq!(texts, ["c()", "d()"]);
        // Both items are in the list, not in each other.
        let list = t.elements.iter().find(|e| e.name == "ul").unwrap();
        let items = t.elements.iter().filter(|e| e.name == "li");
        assert!(items.clone().count() == 2);
        assert!(
            items
                .clone()
                .all(|e| e.parent_start == Some(list.span.start))
        );
        // Real mistakes stay, at their place in the source.
        let src = "<ul><li>a<li>b</ul><div><span></div>";
        let e = &parse(src).errors[0];
        assert_eq!(e.span.unwrap().start, src.find("</div>").unwrap(), "{e:?}");
        assert!(!parse("<div><p>a").errors.is_empty());
    }

    #[test]
    fn implied_closing_tags_follow_angular() {
        // The second line needs an implied tag. No tag in a block closes the first `<p>`.
        let ok = "<p>@if (f({a: 1})) { <div>a</div> <ul><li>b</ul> <li>c }</p>\n<div><p>b</div>";
        for t in [parse(ok), parse_component(ok)] {
            assert!(t.errors.is_empty(), "{:?}", t.errors);
        }
        for src in [
            "<table><caption>a<tr><td>1</td></tr></table>",
            "<div>a</div></body>",
            "<dl><dt>a</dl>",
        ] {
            assert!(parse(src).errors.is_empty(), "{src}");
            assert!(!parse_component(src).errors.is_empty(), "{src}");
        }
        let t = parse_component("<dl><dt>a<dd>b</dl><table><tr><td>1<td>2</table>");
        assert!(t.errors.is_empty(), "{:?}", t.errors);
        assert!(!parse("@if (x) { <div> }<p>a").errors.is_empty());
    }

    #[test]
    fn front_matter_is_no_template() {
        let src = "---\ntitle: \"é <b>\"\n---\n<p (click)=\"a()\">x</p>";
        let t = parse(src);
        assert!(t.errors.is_empty(), "{:?}", t.errors);
        assert_eq!(names(&t), ["p"]);
        assert_eq!(t.elements[0].span.start, src.find("<p").unwrap());
        assert!(!parse("---\n<div>").errors.is_empty());
    }

    #[test]
    fn template_code_is_no_html() {
        for src in [
            "<body{% if a %} class=\"b\"{% endif %}><p>é</p></body>",
            "<a class=\"{% if x == \"é\" %}b{% endif %}\">x</a>",
            "{% if a<b %}<div {% if a %}class=\"a\"{% else %}class=\"b\"{% endif %}>x</div>{% endif %}",
            "---\n---\n<a href={{ url }} {{ attrs }} title=\"{{ \"a\" | t: 1, 2 }}\">x</a>",
            "<option {{#if s}}selected{{/if}}>{{{ x }}}</option>",
            "<a {{ if gt .A 1 }}class=\"b\"{{ end }}>x</a>",
            "{# a <b> #}<{{ tag }} data-{% x %}=\"b\">x</{{ tag }}>",
            "{% comment %}<a{% endcomment %}{%- highlight html -%}<!DOCTYPE{% endhighlight %}<p></p>",
        ] {
            let t = parse(src);
            assert!(t.errors.is_empty(), "{src}: {:?}", t.errors);
            assert!(t.expressions.is_empty(), "{src}: {:?}", t.expressions);
        }
        // Rules see the source.
        let t = parse("<a href={% url %} class=\"{% if x == \"y\" %}b{% endif %}\">x</a>");
        let values: Vec<_> = t.elements[0]
            .attrs
            .iter()
            .map(|a| a.value.as_deref())
            .collect();
        assert_eq!(
            values,
            [Some("{% url %}"), Some("{% if x == \"y\" %}b{% endif %}")]
        );
        // More places for template code.
        for src in [
            "{% x %}<{{ tag }} class=\"a\">x</{{tag}}>",
            "{% x %}<a href=/tags/{{ slug }}/index.html>x</a>",
            "\u{feff}---\na: b\n---\n<p>a</p>",
            "<P>a<P>b<UL><LI>a<LI>b</UL>",
        ] {
            assert!(
                parse(src).errors.is_empty(),
                "{src}: {:?}",
                parse(src).errors
            );
        }
        // `end` and `- x` are Angular too: the file keeps its expressions.
        for src in [
            "{{ start }} {{ end }}",
            "{{- total }} {{ with ? block : range }}",
        ] {
            assert_eq!(parse(src).expressions.len(), 2, "{src}");
        }
        assert!(
            parse("{{ .Title }} {{ range $i := .X }}")
                .expressions
                .is_empty()
        );
        // Real mistakes stay, and Angular keeps its own rules.
        assert!(!parse("{% x %}<div><b></div>").errors.is_empty());
        assert!(!parse("<p title=\"{{ \"a\" }}\"></p>").errors.is_empty());
    }

    #[test]
    fn unterminated_let_has_no_expression() {
        let t = parse("<p></p>\n@let x = café");
        assert!(t.expressions.is_empty());
        assert_eq!(t.errors.len(), 1);
    }

    #[test]
    fn finds_expressions_without_pipes() {
        let src = "<p [title]=\"a.join(', ') | x\" (click)=\"go(); done()\" title=\"Hi {{ n || m }}\"\n\
                   *ngFor=\"let i of items | async; trackBy: t\" *ngIf='c; else e' class=\"k\">{{ v | date: 'y' }}</p>\n\
                   @if (ok(); as r) { <b></b> } @else if (no) { } @for (x of xs.list(); track x.id) { }\n\
                   @switch (s) { @case ('a') { } } @let total = sum(a, b) | number;\n@defer (on idle) { }";
        let t = parse(src);
        let texts: Vec<_> = t.expressions.iter().map(|s| &src[s.start..s.end]).collect();
        assert_eq!(
            texts,
            [
                "a.join(', ')",
                "go(); done()",
                "n || m",
                "items",
                "c",
                "v",
                "ok()",
                "no",
                "xs.list()",
                "s",
                "'a'",
                "sum(a, b)",
            ]
        );
    }

    fn names(t: &Template) -> Vec<&str> {
        t.elements.iter().map(|e| e.name.as_str()).collect()
    }

    #[test]
    fn accepts_tailwind_class_bindings() {
        let src = "<p [class.w-1/2]=\"a\" [class.max-w-[600px]]=\"b\" title=\"x/[y]\">t</p>";
        let t = parse(src);
        assert!(t.errors.is_empty(), "{:?}", t.errors);
        let attrs: Vec<_> = t.elements[0]
            .attrs
            .iter()
            .map(|a| (a.name.as_str(), a.value.as_deref()))
            .collect();
        assert_eq!(
            attrs,
            [
                ("[class.w-1/2]", Some("a")),
                ("[class.max-w-[600px]]", Some("b")),
                ("title", Some("x/[y]"))
            ]
        );
        for name in [
            "[class.data-[state=open]:p-2]",
            "[class.[&>p]:mt-4]",
            "[class.before:content-['é']]",
            "[class.bg-(--x)]",
            "[(ngModel)]",
            "[@fade]",
        ] {
            let t = parse(&format!("<p {name}=\"a\" (click)=\"b\"><i></i></p>"));
            assert!(t.errors.is_empty(), "{name}: {:?}", t.errors);
            assert_eq!(names(&t), ["p", "i"]);
            assert_eq!(t.elements[0].attrs[0].name, name);
            assert_eq!(t.elements[0].attrs[0].value.as_deref(), Some("a"));
            assert_eq!(t.elements[0].attrs[1].name, "(click)");
        }
        // Many unclosed `[` on one line stay fast.
        parse(&format!("<p {}>", "[x ".repeat(20_000)));
        // An unclosed `[` does not hide the next line.
        let t = parse("<p [class.x=\"a\">\n<i [y]=\"b\"></i></p>");
        assert!(names(&t).contains(&"i"), "{:?}", names(&t));
        // A self-closing slash is not part of a name.
        assert!(parse("<input [value]=\"v\"/>").errors.is_empty());
    }

    #[test]
    fn a_lone_lt_is_text() {
        let src = "@if (a < b) {<p>Safari < 18, <3 or <{{ id }}> {{ a < b }}</p>}<b></b>";
        let t = parse(src);
        assert!(t.errors.is_empty(), "{:?}", t.errors);
        assert_eq!(t.elements.len(), 2);
        let texts: Vec<_> = t.expressions.iter().map(|s| &src[s.start..s.end]).collect();
        assert_eq!(texts, ["a < b", "id", "a < b"]);
        for bad in ["<p", "<p></i>", "<p>a <"] {
            assert!(!parse(bad).errors.is_empty(), "{bad}");
        }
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
