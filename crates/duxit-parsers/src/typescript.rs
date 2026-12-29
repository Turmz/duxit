//! TypeScript and JavaScript, via oxc.

use crate::{
    Span, SyntaxError,
    template::{Attr, Element},
};
use oxc_ast::ast;
use oxc_ast_visit::Visit;
use oxc_span::GetSpan;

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

/// A string used as a CSSOM name or object key. A dynamic name only
/// supplies the fixed prefix before the first interpolation or addition.
#[derive(Debug, Clone, Copy)]
pub enum PropertyName {
    Read { dynamic: bool },
    Set { dynamic: bool },
}

/// What duxit's rules need from one TypeScript file, from one parse.
#[derive(Debug, Default)]
pub struct Module {
    /// JSX opening tags, with byte offsets in the original script.
    pub jsx_elements: Vec<Element>,
    /// Static inline templates (`template: \`...\``, `'...'` or `"..."`) of
    /// `@Component({...})` decorators. A template literal with `${...}` is
    /// skipped: Angular needs a static string.
    pub templates: Vec<InlineTemplate>,
    /// `templateUrl` values paired with their owning class spans.
    pub template_urls: Vec<(String, Span)>,
    /// Module specifiers of `import`, `export ... from`, `import()` and JavaScript `require()`.
    pub imports: Vec<Import>,
    /// Every call expression.
    pub calls: Vec<Call>,
    /// Template literals.
    pub literals: Vec<Span>,
    /// Literal context keyed by the start of the string contents.
    pub property_names: std::collections::BTreeMap<usize, PropertyName>,
    /// String contents (without quotes) and static parts of template literals.
    pub strings: Vec<Span>,
    /// Static styles in Angular component metadata, including delimiters.
    pub component_styles: Vec<Span>,
    /// `px` values in inline styles, such as `{ style: "margin: 4px" }`.
    pub style_px: Vec<crate::scss::Px>,
    pub(crate) members: std::collections::BTreeMap<Span, Member>,
    /// oxc reported a syntax error. The facts found are still returned,
    /// but there may be more that oxc could not see.
    pub syntax_error: Option<SyntaxError>,
}

/// Keep one segment per reference, so long chains use linear space.
#[derive(Debug)]
pub(crate) struct Member {
    name: String,
    pub object: Option<Span>,
}

impl Module {
    /// Match an identifier or a dotted suffix, independent of source trivia.
    pub fn matching_members<'a>(&'a self, name: &'a str) -> impl Iterator<Item = Span> + 'a {
        self.members.iter().filter_map(move |(&span, member)| {
            let mut path = name.rsplit('.');
            if member.name != path.next()? {
                return None;
            }
            let mut current = member;
            for expected in path {
                current = self.members.get(&current.object?)?;
                if current.name != expected {
                    return None;
                }
            }
            Some(span)
        })
    }
}

/// The old name of [`Module`].
pub type InlineTemplates = Module;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    pub names: Vec<String>,
    pub source: String,
    /// The string literal, with its quotes.
    pub span: Span,
}

/// `name(args)` or `object.name(args)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub constructor: bool,
    pub receiver: Option<String>,
    /// Bare identifiers and boolean arguments, separate from strings.
    pub identifiers: Vec<Option<String>>,
    pub name: String,
    /// Called as a member (`x.name(...)`).
    pub member: bool,
    /// Each argument's value if it is a static string, else `None`.
    pub args: Vec<Option<String>>,
    pub span: Span,
}

/// Find the inline templates of `src`. See [`module`].
pub fn inline_templates(src: &str) -> Module {
    module(src)
}

/// Parse `src` once and collect its [`Module`] facts.
pub fn module(src: &str) -> Module {
    module_for_extension(src, "ts")
}

/// Parse a script using the grammar for its file extension.
pub fn module_for_extension(src: &str, ext: &str) -> Module {
    use oxc_span::SourceType;
    let kind = match ext {
        "jsx" => SourceType::jsx(),
        "tsx" => SourceType::tsx(),
        "js" => SourceType::unambiguous().with_jsx(true),
        "mjs" => SourceType::mjs().with_jsx(true),
        "cjs" => SourceType::cjs().with_jsx(true),
        "d.ts" => SourceType::d_ts(),
        _ => SourceType::ts(),
    };
    let alloc = Allocator::default();
    // A `.js` file may be CommonJS, where Node allows a top-level `return`.
    let options = oxc_parser::ParseOptions {
        allow_return_outside_function: ext == "js",
        ..Default::default()
    };
    let ret = oxc_parser::Parser::new(&alloc, src, kind)
        .with_options(options)
        .parse();
    let mut finder = Finder {
        javascript: kind.is_javascript(),
        src,
        jsx_parents: Default::default(),
        out: Module::default(),
    };
    finder.visit_program(&ret.program);
    Module {
        syntax_error: ret.diagnostics.first().map(|d| SyntaxError {
            message: d.message.to_string(),
            span: d
                .labels
                .first()
                .map(|l| Span::new(l.offset() as usize, (l.offset() + l.len()) as usize)),
        }),
        ..finder.out
    }
}

/// Object literals and spreads in bindings need expression grammar.
/// Multi-statement event handlers use the script grammar instead.
pub fn expression_calls(src: &str) -> Vec<Call> {
    let alloc = Allocator::default();
    let Ok(expr) =
        oxc_parser::Parser::new(&alloc, src, oxc_span::SourceType::ts()).parse_expression()
    else {
        return module(src).calls;
    };
    let mut finder = Finder {
        javascript: false,
        src,
        jsx_parents: Default::default(),
        out: Module::default(),
    };
    finder.visit_expression(&expr);
    finder.out.calls
}

enum JsxParent {
    Element(usize),
    Fragment(usize),
}

struct Finder<'s> {
    javascript: bool,
    src: &'s str,
    jsx_parents: std::collections::BTreeMap<u32, JsxParent>,
    out: Module,
}

fn span_of(s: oxc_span::Span) -> Span {
    Span::new(s.start as usize, s.end as usize)
}

pub(crate) fn literal_string(src: &str) -> Option<(String, Span)> {
    let alloc = Allocator::default();
    let expr = oxc_parser::Parser::new(&alloc, src, oxc_span::SourceType::ts())
        .parse_expression()
        .ok()?;
    let inner = expr.get_inner_expression();
    let s = span_of(inner.span());
    Some((static_string(inner)?, Span::new(s.start + 1, s.end - 1)))
}

fn static_string(e: &ast::Expression) -> Option<String> {
    match e {
        ast::Expression::StringLiteral(s) => s.value.as_str().map(str::to_string),
        ast::Expression::TemplateLiteral(t) if t.expressions.is_empty() => t
            .quasis
            .first()
            .and_then(|q| q.value.cooked.and_then(|c| c.as_str().map(str::to_string))),
        _ => None,
    }
}

fn receiver_path(mut expr: &ast::Expression) -> Option<String> {
    let mut segments = Vec::new();
    loop {
        match expr.get_inner_expression() {
            ast::Expression::StaticMemberExpression(m) => {
                segments.push(m.property.name.as_str());
                expr = &m.object;
            }
            ast::Expression::Identifier(id) => {
                segments.push(id.name.as_str());
                break;
            }
            ast::Expression::ThisExpression(_) => {
                segments.push("this");
                break;
            }
            _ => return None,
        }
    }
    segments.reverse();
    Some(segments.join("."))
}

impl Finder<'_> {
    fn call(
        &mut self,
        callee: &ast::Expression,
        arguments: &[ast::Argument],
        span: oxc_span::Span,
        constructor: bool,
    ) {
        let (name, member, receiver) = match callee {
            ast::Expression::Identifier(id) => (id.name.to_string(), false, None),
            ast::Expression::StaticMemberExpression(m) => {
                let receiver = receiver_path(&m.object);
                (m.property.name.to_string(), true, receiver)
            }
            _ => return,
        };
        if !constructor
            && matches!(name.as_str(), "getPropertyValue" | "setProperty")
            && let Some(first) = arguments.first().and_then(ast::Argument::as_expression)
        {
            let mut value = first.get_inner_expression();
            let mut dynamic = false;
            while let ast::Expression::BinaryExpression(binary) = value
                && binary.operator.as_str() == "+"
            {
                dynamic = true;
                value = binary.left.get_inner_expression();
            }
            if let ast::Expression::TemplateLiteral(t) = value {
                dynamic |= !t.expressions.is_empty();
            }
            if matches!(
                value,
                ast::Expression::StringLiteral(_) | ast::Expression::TemplateLiteral(_)
            ) {
                let start = value.span().start as usize + 1;
                if name == "getPropertyValue" {
                    self.out
                        .property_names
                        .insert(start, PropertyName::Read { dynamic });
                } else if let Some(second) = arguments.get(1)
                    && !second
                        .as_expression()
                        .and_then(|v| static_string(v.get_inner_expression()))
                        .is_some_and(|v| v.is_empty())
                {
                    // CSSOM treats setProperty(name, "") as removal.
                    self.out
                        .property_names
                        .insert(start, PropertyName::Set { dynamic });
                }
            }
        }
        let args: Vec<_> = arguments
            .iter()
            .map(|a| a.as_expression().and_then(static_string))
            .collect();
        if name == "assign"
            && receiver.as_deref() == Some("Object")
            && let [target, sources @ ..] = arguments
            && target.as_expression().is_some_and(is_style)
        {
            for source in sources.iter().filter_map(ast::Argument::as_expression) {
                self.style(source);
            }
        }
        if let [Some(first), ..] = args.as_slice()
            && let Some(value) = arguments.get(1).and_then(ast::Argument::as_expression)
        {
            if name == "setAttribute" && first.eq_ignore_ascii_case("style") {
                self.style_text(value, None);
            } else if name == "setProperty"
                && matches!(callee, ast::Expression::StaticMemberExpression(m) if is_style(&m.object))
            {
                self.style_text(value, Some(first));
            }
        }
        let identifiers = arguments
            .iter()
            .map(|a| match a.as_expression()? {
                ast::Expression::Identifier(i) => Some(i.name.to_string()),
                ast::Expression::BooleanLiteral(b) => Some(b.value.to_string()),
                _ => None,
            })
            .collect();
        self.out.calls.push(Call {
            constructor,
            member,
            receiver,
            name,
            args,
            identifiers,
            span: span_of(span),
        });
    }

    /// The value of a `style`: declarations, or an object of properties.
    fn style(&mut self, value: &ast::Expression) {
        for value in branches(value) {
            let ast::Expression::ObjectExpression(object) = value else {
                self.style_text(value, None);
                continue;
            };
            for item in &object.properties {
                if let ast::ObjectPropertyKind::ObjectProperty(p) = item
                    && let Some(key) = p.key.static_name()
                    && let Some(key) = key.as_js_str().as_str()
                    // Another object can be called `style` too.
                    && takes_length(&kebab(key))
                {
                    self.style_text(&p.value, Some(key));
                }
            }
        }
    }

    /// Read a string as CSS: the value of `property`, or declarations.
    fn style_text(&mut self, value: &ast::Expression, property: Option<&str>) {
        for value in branches(value) {
            let holes: Vec<_> = match value {
                ast::Expression::StringLiteral(_) => Vec::new(),
                ast::Expression::TemplateLiteral(t) => t
                    .quasis
                    .windows(2)
                    .map(|q| (span_of(q[0].span).end, span_of(q[1].span).start))
                    .collect(),
                _ => continue,
            };
            self.css(span_of(value.span()), &holes, property);
        }
    }

    /// Collect the px values of the CSS in a quoted `span`. `holes` are the
    /// `${...}` in it.
    fn css(&mut self, span: Span, holes: &[(usize, usize)], property: Option<&str>) {
        let start = span.start + 1;
        let Some(raw) = self.src.get(start..span.end - 1) else {
            return;
        };
        let mut raw = raw.to_owned();
        let name = |c: char| c.is_alphanumeric() || "-_".contains(c);
        if !raw.to_ascii_lowercase().contains("px")
            || !property.unwrap_or_default().chars().all(name)
        {
            return;
        }
        for (from, to) in holes {
            let (from, to) = (from - start, to - start);
            // `margin: 4px; ${more}` holds declarations. Elsewhere it becomes a
            // word, so in `${size}px` no number is found.
            let before = raw[..from].trim_end();
            let declarations = property.is_none()
                && (before.is_empty() || before.ends_with(';'))
                && !raw[to..].starts_with(name)
                && !raw[to..].trim_start().starts_with(':');
            let with = if declarations { " " } else { "x" };
            raw.replace_range(from..to, &with.repeat(to - from));
        }
        let (text, offsets) = cook(&raw, start);
        let mut css = String::from("a{");
        if let Some(property) = property {
            css.push_str(&kebab(property));
            css.push(':');
        }
        let head = css.len();
        css.push_str(&text);
        css.push('}');
        let sheet = crate::scss::stylesheet(&css);
        // Not CSS, so not a style.
        if !sheet.errors.is_empty() {
            return;
        }
        for mut px in sheet.px {
            let at = |i: usize| offsets.get(i.checked_sub(head)?).copied();
            let (Some(from), Some(to)) = (at(px.span.start), at(px.span.end)) else {
                continue;
            };
            px.span = Span::new(from, to);
            // The script can read the value back as px (`parseInt`).
            px.convertible = false;
            self.out.style_px.push(px);
        }
    }

    fn import(&mut self, s: &ast::StringLiteral, names: Vec<String>) {
        let Some(source) = s.value.as_str() else {
            return; // a lone surrogate: no real module has one
        };
        self.out.imports.push(Import {
            names,
            source: source.to_string(),
            span: span_of(s.span),
        });
    }
}

fn jsx_font_size(expr: &ast::Expression) -> Option<String> {
    let ast::Expression::ObjectExpression(obj) = expr else {
        return None;
    };
    for item in obj.properties.iter().rev() {
        // A later spread or computed key could override an earlier size.
        let ast::ObjectPropertyKind::ObjectProperty(p) = item else {
            return None;
        };
        let key = p.key.static_name()?;
        if key.as_js_str().as_str() == Some("fontSize") {
            return match p.value.get_inner_expression() {
                ast::Expression::NumericLiteral(n) => Some(format!("{}px", n.value)),
                value => static_string(value),
            };
        }
    }
    None
}

/// The values an expression can have: both sides of a condition.
fn branches<'b, 'a>(value: &'b ast::Expression<'a>) -> Vec<&'b ast::Expression<'a>> {
    let mut out = Vec::new();
    let mut stack = vec![value];
    while let Some(value) = stack.pop() {
        match value.get_inner_expression() {
            ast::Expression::ConditionalExpression(c) => {
                stack.extend([&c.alternate, &c.consequent]);
            }
            ast::Expression::LogicalExpression(l) => stack.extend([&l.right, &l.left]),
            value => out.push(value),
        }
    }
    out
}

/// `marginTop` as CSS writes it. `--myVar` and `margin-top` stay.
fn kebab(property: &str) -> String {
    if property.contains('-') {
        return property.to_owned();
    }
    let mut out = String::new();
    for c in property.chars() {
        if c.is_ascii_uppercase() {
            out.push('-');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// CSS properties that take a length, or the first words of their names.
const LENGTH_PROPERTIES: &[&str] = &[
    "backdrop-filter",
    "background",
    "block-size",
    "border",
    "bottom",
    "box-shadow",
    "clip",
    "clip-path",
    "column",
    "columns",
    "contain-intrinsic",
    "cx",
    "cy",
    "filter",
    "flex",
    "font",
    "gap",
    "grid",
    "height",
    "inline-size",
    "inset",
    "left",
    "letter-spacing",
    "line-height",
    "margin",
    "mask",
    "max",
    "min",
    "object-position",
    "offset",
    "outline",
    "overflow-clip-margin",
    "padding",
    "perspective",
    "r",
    "right",
    "row-gap",
    "rx",
    "ry",
    "scroll-margin",
    "scroll-padding",
    "shape",
    "stroke",
    "tab-size",
    "text-decoration",
    "text-indent",
    "text-shadow",
    "text-stroke",
    "text-underline",
    "top",
    "transform",
    "translate",
    "vertical-align",
    "width",
    "word-spacing",
    "x",
    "y",
];

fn takes_length(property: &str) -> bool {
    if property.starts_with("--") {
        return true;
    }
    let name = ["-webkit-", "-moz-", "-ms-"]
        .iter()
        .find_map(|vendor| property.strip_prefix(vendor))
        .unwrap_or(property);
    LENGTH_PROPERTIES.iter().any(|p| {
        name.strip_prefix(p)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
    })
}

/// Is `value` the `style` of an element: `style` or `el.style`?
fn is_style(value: &ast::Expression) -> bool {
    match value.get_inner_expression() {
        ast::Expression::Identifier(id) => id.name == "style",
        ast::Expression::StaticMemberExpression(m) => m.property.name == "style",
        ast::Expression::ChainExpression(c) => matches!(
            &c.expression,
            ast::ChainElement::StaticMemberExpression(m) if m.property.name == "style"
        ),
        _ => false,
    }
}

impl<'a> Visit<'a> for Finder<'_> {
    fn visit_jsx_element(&mut self, it: &ast::JSXElement<'a>) {
        let index = self.out.jsx_elements.len();
        for child in &it.children {
            if let ast::JSXChild::Element(child) = child {
                self.jsx_parents.insert(
                    child.opening_element.span.start,
                    JsxParent::Element(it.opening_element.span.start as usize),
                );
            }
        }
        oxc_ast_visit::walk::walk_jsx_element(self, it);
        self.out.jsx_elements[index].empty = it.children.is_empty();
    }

    fn visit_jsx_fragment(&mut self, it: &ast::JSXFragment<'a>) {
        for child in &it.children {
            if let ast::JSXChild::Element(child) = child {
                self.jsx_parents.insert(
                    child.opening_element.span.start,
                    JsxParent::Fragment(it.span.start as usize),
                );
            }
        }
        oxc_ast_visit::walk::walk_jsx_fragment(self, it);
    }

    fn visit_jsx_opening_element(&mut self, it: &ast::JSXOpeningElement<'a>) {
        let text = |s: oxc_span::Span| s.source_text(self.src).to_owned();
        let mut attrs = Vec::new();
        for item in &it.attributes {
            // A spread has no statically known attribute names.
            let ast::JSXAttributeItem::Attribute(a) = item else {
                continue;
            };
            let quoted =
                |v, s: oxc_span::Span| (v, Span::new(s.start as usize + 1, s.end as usize - 1));
            let jsx_font_size = match &a.value {
                Some(ast::JSXAttributeValue::ExpressionContainer(c))
                    if a.name.span().source_text(self.src) == "style" =>
                {
                    c.expression
                        .as_expression()
                        .map(ast::Expression::get_inner_expression)
                        .and_then(jsx_font_size)
                }
                _ => None,
            };
            if a.name.span().source_text(self.src) == "style" {
                match &a.value {
                    Some(ast::JSXAttributeValue::ExpressionContainer(c)) => {
                        if let Some(value) = c.expression.as_expression() {
                            self.style(value);
                        }
                    }
                    // React rejects a string, but Solid and Preact accept it.
                    Some(ast::JSXAttributeValue::StringLiteral(s)) => {
                        self.css(span_of(s.span), &[], None);
                    }
                    _ => {}
                }
            }
            let mut boolean = None;
            let (value, value_span) = match &a.value {
                Some(ast::JSXAttributeValue::StringLiteral(s)) => {
                    s.value.as_str().map(|v| quoted(v.to_owned(), s.span))
                }
                Some(ast::JSXAttributeValue::ExpressionContainer(c)) => c
                    .expression
                    .as_expression()
                    .map(ast::Expression::get_inner_expression)
                    .and_then(|expr| match expr {
                        // Numeric and boolean literals have no surrounding quotes.
                        ast::Expression::NumericLiteral(n) => {
                            Some((n.value.to_string(), span_of(n.span)))
                        }
                        ast::Expression::BooleanLiteral(b) => {
                            boolean = Some(b.value);
                            Some((b.value.to_string(), span_of(b.span)))
                        }
                        _ => static_string(expr).map(|v| quoted(v, expr.span())),
                    }),
                _ => None,
            }
            .unzip();
            attrs.push(Attr {
                name: text(a.name.span()),
                boolean,
                jsx_font_size,
                value,
                span: span_of(a.span),
                value_span,
            });
        }
        let (parent_start, jsx_group) = match self.jsx_parents.remove(&it.span.start) {
            Some(JsxParent::Element(start)) => (Some(start), None),
            Some(JsxParent::Fragment(start)) => (None, Some(start)),
            None => (None, Some(it.span.start as usize)),
        };
        self.out.jsx_elements.push(Element {
            empty: true,
            parent_start,
            jsx_group,
            names: crate::template::Names::Exact,
            name: text(it.name.span()),
            span: span_of(it.span),
            attrs,
        });
        // Keep visiting expressions and nested JSX inside props.
        oxc_ast_visit::walk::walk_jsx_opening_element(self, it);
    }

    fn visit_import_declaration(&mut self, it: &ast::ImportDeclaration<'a>) {
        let names = it
            .specifiers
            .iter()
            .flatten()
            .filter_map(|s| match s {
                ast::ImportDeclarationSpecifier::ImportSpecifier(i) => {
                    Some(i.imported.name().to_string())
                }
                _ => None,
            })
            .collect();
        self.import(&it.source, names);
    }

    fn visit_export_from_declaration(&mut self, it: &ast::ExportFromDeclaration<'a>) {
        self.import(&it.source, Vec::new());
    }

    fn visit_export_all_declaration(&mut self, it: &ast::ExportAllDeclaration<'a>) {
        self.import(&it.source, Vec::new());
    }

    fn visit_import_expression(&mut self, it: &ast::ImportExpression<'a>) {
        // `import('x')` and ``import(`x`)``; an interpolated path is dynamic.
        if let Some(source) = static_string(&it.source) {
            self.out.imports.push(Import {
                names: Vec::new(),
                source,
                span: span_of(oxc_span::GetSpan::span(&it.source)),
            });
        }
        oxc_ast_visit::walk::walk_import_expression(self, it);
    }

    fn visit_call_expression(&mut self, it: &ast::CallExpression<'a>) {
        if self.javascript
            && matches!(&it.callee, ast::Expression::Identifier(id) if id.name == "require")
            && let [arg] = it.arguments.as_slice()
            && let Some(expr) = arg.as_expression()
            && let Some(source) = static_string(expr)
        {
            self.out.imports.push(Import {
                names: Vec::new(),
                source,
                span: span_of(expr.span()),
            });
        }
        self.call(&it.callee, &it.arguments, it.span, false);
        oxc_ast_visit::walk::walk_call_expression(self, it);
    }

    fn visit_new_expression(&mut self, it: &ast::NewExpression<'a>) {
        self.call(&it.callee, &it.arguments, it.span, true);
        oxc_ast_visit::walk::walk_new_expression(self, it);
    }

    fn visit_object_property(&mut self, it: &ast::ObjectProperty<'a>) {
        if let ast::PropertyKey::StaticStringLiteral(key) | ast::PropertyKey::StringLiteral(key) =
            &it.key
        {
            self.out.property_names.insert(
                key.span.start as usize + 1,
                PropertyName::Set { dynamic: false },
            );
        }
        if it
            .key
            .static_name()
            .is_some_and(|key| key.as_js_str().as_str() == Some("style"))
        {
            self.style(&it.value);
        }
        oxc_ast_visit::walk::walk_object_property(self, it);
    }

    fn visit_assignment_expression(&mut self, it: &ast::AssignmentExpression<'a>) {
        let target = match &it.left {
            ast::AssignmentTarget::StaticMemberExpression(m) => {
                Some((&m.object, m.property.name.to_string()))
            }
            // `el.style["margin-top"]`
            ast::AssignmentTarget::ComputedMemberExpression(m) => {
                static_string(&m.expression).map(|name| (&m.object, name))
            }
            _ => None,
        };
        if let Some((object, property)) = target {
            if property == "style" {
                self.style(&it.right);
            } else if is_style(object) {
                self.style_text(&it.right, (property != "cssText").then_some(&property));
            }
        }
        oxc_ast_visit::walk::walk_assignment_expression(self, it);
    }

    fn visit_string_literal(&mut self, it: &ast::StringLiteral<'a>) {
        let span = span_of(it.span);
        if span.end >= span.start + 2 {
            self.out
                .strings
                .push(Span::new(span.start + 1, span.end - 1));
        }
    }

    fn visit_template_literal(&mut self, it: &ast::TemplateLiteral<'a>) {
        self.out.literals.push(span_of(it.span));
        // Expressions have their own AST visits. Don't scan their comments
        // or count nested strings twice.
        self.out
            .strings
            .extend(it.quasis.iter().map(|q| span_of(q.span)));
        oxc_ast_visit::walk::walk_template_literal(self, it);
    }

    fn visit_static_member_expression(&mut self, it: &ast::StaticMemberExpression<'a>) {
        self.out.members.insert(
            span_of(it.span),
            Member {
                name: it.property.name.to_string(),
                object: Some(span_of(it.object.get_inner_expression().span())),
            },
        );
        oxc_ast_visit::walk::walk_static_member_expression(self, it);
    }

    fn visit_identifier_reference(&mut self, it: &ast::IdentifierReference<'a>) {
        self.out.members.insert(
            span_of(it.span),
            Member {
                name: it.name.to_string(),
                object: None,
            },
        );
    }

    fn visit_this_expression(&mut self, it: &ast::ThisExpression) {
        self.out.members.insert(
            span_of(it.span),
            Member {
                name: "this".into(),
                object: None,
            },
        );
    }

    fn visit_class(&mut self, it: &ast::Class<'a>) {
        for decorator in &it.decorators {
            self.component(decorator, span_of(it.span));
        }
        oxc_ast_visit::walk::walk_class(self, it);
    }
}

impl Finder<'_> {
    fn component(&mut self, it: &ast::Decorator<'_>, owner: Span) {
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
            let key = key.as_ref().and_then(|k| k.as_js_str().as_str());
            if key == Some("templateUrl") {
                if let Some(url) = static_string(&p.value) {
                    self.out.template_urls.push((url, owner));
                }
                continue;
            }
            if key == Some("styles") {
                let mut add = |value: &ast::Expression| {
                    if matches!(value, ast::Expression::StringLiteral(_))
                        || matches!(value, ast::Expression::TemplateLiteral(t) if t.expressions.is_empty())
                    {
                        self.out.component_styles.push(span_of(value.span()));
                    }
                };
                if let ast::Expression::ArrayExpression(array) = &p.value {
                    for element in &array.elements {
                        if let Some(value) = element.as_expression() {
                            add(value);
                        }
                    }
                } else {
                    add(&p.value);
                }
                continue;
            }
            if key != Some("template") {
                continue;
            }
            // The span includes the delimiters; the text sits between them.
            let span = match &p.value {
                ast::Expression::TemplateLiteral(t) if t.expressions.is_empty() => t.span,
                ast::Expression::StringLiteral(s) => s.span,
                _ => continue,
            };
            let span = Span::new(span.start as usize + 1, span.end as usize - 1);
            self.out.templates.push(InlineTemplate::new(self.src, span));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jsx_facts_preserve_names_and_source_ranges() {
        let src = include_str!("../../../tests/react/Controls.jsx");
        let m = module_for_extension(src, "jsx");
        assert!(m.syntax_error.is_none());
        assert_eq!(m.imports[0].source, "./ui");
        let tags = &m.jsx_elements;
        assert_eq!(
            tags.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            ["Input", "ui.Input", "input", "input"]
        );
        assert!(tags[1].attrs.is_empty());
        assert_eq!(tags[2].attr("type").unwrap().value, None);
        assert!(tags[2].attr("disabled").is_some());
        assert!(tags[2].attr("Disabled").is_none());
        let span = tags[3].span;
        assert_eq!(&src[span.start..span.end], r#"<input type="checkbox" />"#);
        let src = include_str!("../../../tests/react/List.tsx");
        let m = module_for_extension(src, "tsx");
        assert!(m.syntax_error.is_none());
        let attr = m.jsx_elements[1].attr("type").unwrap();
        assert_eq!(attr.value.as_deref(), Some("radio"));
        let span = attr.value_span.unwrap();
        assert_eq!(&src[span.start..span.end], "radio");
    }

    #[test]
    fn jsx_numeric_and_boolean_values_keep_unquoted_spans() {
        let src = "const field = <input tabIndex={12} aria-hidden={true} title={label} />;";
        let m = module_for_extension(src, "tsx");
        let el = &m.jsx_elements[0];
        for (name, expected) in [("tabIndex", "12"), ("aria-hidden", "true")] {
            let attr = el.attr(name).unwrap();
            assert_eq!(attr.value.as_deref(), Some(expected));
            let span = attr.value_span.unwrap();
            assert_eq!(&src[span.start..span.end], expected);
        }
        assert!(el.attr("title").unwrap().value.is_none());
    }

    #[test]
    fn declaration_files_need_no_initializer() {
        let src = "export const memory: WebAssembly.Memory;";
        assert!(module_for_extension(src, "d.ts").syntax_error.is_none());
        assert!(module_for_extension(src, "ts").syntax_error.is_some());
    }

    #[test]
    fn javascript_imports_and_spans() {
        let cases = [
            ("js", "import mod from 'pkg';"),
            ("js", "const mod = import('pkg');"),
            ("js", "const mod = require('pkg');"),
            ("mjs", "import mod from 'pkg';"),
            ("cjs", "if (!ok) return; module.exports = require('pkg');"),
            // A CommonJS build script with a `.js` extension.
            ("js", "const mod = require('pkg');\nif (!ok) return;"),
        ];
        for (ext, src) in cases {
            let m = module_for_extension(src, ext);
            assert!(m.syntax_error.is_none(), "{src}");
            assert_eq!(m.imports.len(), 1);
            let import = &m.imports[0];
            assert_eq!(import.source, "pkg");
            assert_eq!(&src[import.span.start..import.span.end], "'pkg'");
        }
        let dynamic = module_for_extension(
            "require(name); require(`pkg/${name}`); obj.require('pkg');",
            "cjs",
        );
        assert!(dynamic.imports.is_empty());
        assert_eq!(dynamic.calls.len(), 3);
    }

    #[test]
    fn typescript_parses() {
        let alloc = Allocator::default();
        let ret = parse(&alloc, "import type { A } from 'a';\nclass B {}\n");
        assert!(!ret.diagnostics.has_errors());
        assert_eq!(ret.program.body.len(), 2);
    }

    #[test]
    fn collects_imports_calls_and_template_urls() {
        let src = "import { a } from '@angular/router';\nimport type { B } from './b';\n\
                   export * from 'c';\nexport { d } from \"d\";\nconst e = import('e');\nimport(`f`); import(`g/${x}`);\n\
                   @Component({ templateUrl: './x.html' })\nclass X { f() { return xs?.join(', ') + join(`;`, y(z)); } }\n";
        let m = module(src);
        assert_eq!(m.syntax_error, None);
        let imports: Vec<_> = m.imports.iter().map(|i| i.source.as_str()).collect();
        assert_eq!(imports, ["@angular/router", "./b", "c", "d", "e", "f"]);
        assert_eq!(
            &src[m.imports[0].span.start..m.imports[0].span.end],
            "'@angular/router'"
        );
        assert_eq!(m.template_urls[0].0, "./x.html");
        let calls: Vec<_> = m
            .calls
            .iter()
            .map(|c| (c.name.as_str(), c.member, c.args.clone()))
            .collect();
        assert_eq!(
            calls,
            [
                ("Component", false, vec![None]),
                ("join", true, vec![Some(", ".into())]),
                ("join", false, vec![Some(";".into()), None]),
                ("y", false, vec![None]),
            ]
        );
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
