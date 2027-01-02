//! SCSS, via Biome's CSS parser in SCSS mode, and the facts duxit's rules
//! read from it ([`Stylesheet`]).

use crate::template::{find, string_end};
use crate::{Span, SyntaxError};
pub use biome_css_parser::CssParse;
pub use biome_css_syntax as syntax;
use biome_css_syntax::{CssSyntaxKind as K, CssSyntaxNode};

/// Tailwind syntax such as `@apply` parses only in Tailwind mode, but that
/// mode rejects Sass such as `@forward 'a' as a-*`. So use it only when it
/// gives fewer errors than the normal mode.
pub fn parse(src: &str) -> CssParse {
    parse_as(src, false)
}

/// `sass`: the Sass compiler reads it, so PostCSS syntax is an error.
fn parse_as(src: &str, sass: bool) -> CssParse {
    let parse = |src: &str, options| {
        biome_css_parser::parse_css(src, biome_languages::CssFileSource::scss(), options)
    };
    let options = biome_css_parser::CssParserOptions {
        // `:deep()` and `:slotted()` in Vue, `:global()` in Svelte and CSS Modules.
        css_modules: biome_css_parser::CssModulesKind::Vue,
        ..Default::default()
    };
    let normal = parse(src, options);
    if !normal.has_errors() {
        return normal;
    }
    let src = &mask(src, sass);
    let normal = parse(src, options);
    if !normal.has_errors() {
        return normal;
    }
    // Sass needs `@apply x #{!important}`; Biome reads only the plain form.
    let plain = src.replace("#{!important}", "   !important");
    let tailwind = parse(&plain, options.allow_tailwind_directives());
    if tailwind.diagnostics().len() < normal.diagnostics().len() {
        tailwind
    } else {
        normal
    }
}

/// Rewrite valid code that Biome rejects, without moving any byte. Comments
/// and strings stay, so their ends do not move.
fn mask(src: &str, sass: bool) -> String {
    let mut out = src
        // Vue. Biome wants a plain selector inside `:deep()`.
        .replace(":deep(>", ":deep( ")
        .replace(":deep()", ":empty ")
        // Old browsers.
        .replace("alpha(opacity=", "alpha(opacity ")
        .replace("@-moz-document url-prefix()", "@media all                 ");
    let b = out.as_bytes();
    let mut edits = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let rest = &out.as_bytes()[i..];
        if rest.starts_with(b"/*") {
            i = find(b, i + 2, b"*/").map_or(b.len(), |e| e + 2);
        } else if rest.starts_with(b"//") {
            i = find(b, i, b"\n").unwrap_or(b.len());
        } else if matches!(b[i], b'"' | b'\'') {
            i = string_end(b, i + 1, b[i]).unwrap_or(i) + 1;
        } else if !sass && rest.starts_with(b"@mixin ") {
            // PostCSS, as in Mantine: `@mixin smaller-than $size {`.
            i += "@mixin ".len();
            let len = b[i..].iter().position(|c| b"{};(\n\"'/".contains(c));
            let end = len.map_or(b.len(), |len| i + len);
            let name = b[i..end].iter().position(|c| *c != b' ').unwrap_or(0);
            let args = b[i + name..end].iter().position(|c| *c == b' ');
            if let Some(args) = args
                && b.get(end) == Some(&b'{')
            {
                edits.push((i + name + args..end, " "));
            }
            i = end;
        } else if rest.starts_with(b":host-context(") {
            // Angular also accepts `:host-context(.a .b)`.
            i += ":host-context(".len();
            let start = i;
            let mut depth = 0;
            while i < b.len() && !b"{};".contains(&b[i]) && (depth > 0 || b[i] != b')') {
                depth += i32::from(b[i] == b'(') - i32::from(b[i] == b')');
                i += 1;
            }
            if b.get(i) == Some(&b')') {
                edits.push((start..i, "_"));
            }
        } else if rest.starts_with(b"::highlight(") {
            // Sass: `::highlight(syntax-#{$name})`.
            i += "::highlight(".len();
            while i < b.len() && !b");{}".contains(&b[i]) {
                if b[i..].starts_with(b"#{")
                    && let Some(end) = find(b, i, b"}")
                {
                    edits.push((i..end + 1, "_"));
                    i = end;
                }
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    for (range, with) in edits {
        out.replace_range(range.clone(), &with.repeat(range.len()));
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    pub block: usize,
    pub span: Span,
    pub in_keyframes: bool,
    /// Reconstructed only for declarations containing comment trivia.
    pub uncommented: Option<String>,
}

/// What duxit's rules need from one stylesheet. Spans are byte ranges in
/// the source.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Stylesheet {
    /// At-rule headers without the body or trailing semicolon.
    pub at_rules: Vec<Span>,
    /// Full declaration spans for patterns, including custom properties and !important.
    pub declaration_spans: Vec<Span>,
    /// `@use`, `@forward` and `@import` targets, as written.
    pub imports: Vec<Import>,
    /// Dimensions with the unit `px` (`4px`, `-2px`).
    pub px: Vec<Px>,
    /// Custom properties defined here (`--op-x: ...`). A name may hold an
    /// interpolation (`--op-space-#{$i}`).
    pub defines: Vec<Named>,
    /// Custom properties read with `var(--x)`.
    pub uses: Vec<Named>,
    /// Ordinary property spans paired with the opening offset of their declaration list.
    pub declarations: Vec<Declaration>,
    /// Nested light-dark() calls, including a direct reference to a locally defined pair.
    pub nested_light_dark: Vec<Span>,
    /// Font-size values declared on native form field selectors.
    pub field_font_sizes: Vec<Span>,
    /// A root font-size other than the browser's default makes a 16px rem unsafe to assume.
    pub sets_root_font_size: bool,
    /// Style rules whose selector has `:hover`.
    pub hover_rules: Vec<HoverRule>,
    /// `transition*` and `animation*` declarations.
    pub motion: Vec<Named>,
    /// The file has `@media (hover: none)`.
    pub media_hover_none: bool,
    /// The file has a `@media (prefers-reduced-motion ...)` query.
    pub media_reduced_motion: bool,
    pub errors: Vec<SyntaxError>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    /// `use`, `forward` or `import`.
    pub kind: &'static str,
    pub url: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub name: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Px {
    pub span: Span,
    /// The number before `px`, as written (`-2`, `0.5`).
    pub number: String,
    /// The property or Sass variable it belongs to, as written.
    pub property: Option<String>,
    /// Replacing it with a `rem` value keeps the CSS valid and the meaning
    /// the same (see [`convertible`]).
    pub convertible: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoverRule {
    /// The selector.
    pub span: Span,
    /// Properties declared directly in the rule's block, with the span of
    /// the whole declaration.
    pub properties: Vec<Named>,
    /// Every selector styles a part of a scrollbar.
    pub scrollbar: bool,
}

fn span(n: &CssSyntaxNode) -> Span {
    let r = n.text_trimmed_range();
    Span::new(r.start().into(), r.end().into())
}

fn is_media_feature(n: &CssSyntaxNode, feature: &str, value: Option<&str>) -> bool {
    let mut kids = n.children();
    kids.next().is_some_and(|k| k.text_trimmed() == feature)
        && value.is_none_or(|v| kids.next().is_some_and(|k| k.text_trimmed() == v))
        && n.ancestors().any(|a| a.kind() == K::CSS_MEDIA_AT_RULE)
}

/// CSS functions that take any length, so `px` → `rem` inside them is safe.
const LENGTH_FUNCTIONS: &[&str] = &[
    "calc",
    "min",
    "max",
    "clamp",
    "var",
    "env",
    "minmax",
    "fit-content",
    "repeat",
    "translate",
    "translatex",
    "translatey",
    "translatez",
    "translate3d",
    "drop-shadow",
    "blur",
    "inset",
    "circle",
    "ellipse",
    "polygon",
    "rect",
    "linear-gradient",
    "radial-gradient",
    "conic-gradient",
    "repeating-linear-gradient",
    "repeating-radial-gradient",
    "repeating-conic-gradient",
];
const MATH_FUNCTIONS: &[&str] = &["calc", "min", "max", "clamp"];

/// The name in the declaration around a value. Sass can nest it:
/// `border: { width: 1px }` is `border-width`.
fn property(n: &CssSyntaxNode) -> Option<String> {
    let mut names: Vec<_> = n
        .ancestors()
        .filter(|a| {
            matches!(
                a.kind(),
                K::CSS_GENERIC_PROPERTY
                    | K::SCSS_VARIABLE_DECLARATION
                    | K::SCSS_NESTING_DECLARATION
            )
        })
        .filter_map(|d| d.children().next())
        .map(|name| name.text_trimmed().to_string())
        .collect();
    names.reverse();
    (!names.is_empty()).then(|| names.join("-"))
}

/// Can the `px` dimension `n` become `rem` without changing the result?
/// Only in a declaration (not an `@media` prelude, where `rem` ignores the
/// root font size), not in Sass arithmetic outside a CSS math function
/// (`$gap + 8px` needs matching units), not in a Sass or unknown function
/// (`math.div`, `rem(4px)`), and not in the root's own `font-size`.
fn convertible(n: &CssSyntaxNode) -> bool {
    let function_name = |f: &CssSyntaxNode| {
        f.children()
            .next()
            .map(|c| c.text_trimmed().to_string().to_ascii_lowercase())
            .unwrap_or_default()
    };
    // The nodes between the dimension and its declaration, innermost first.
    let mut path = Vec::new();
    for a in n.ancestors() {
        if a.kind() == K::CSS_DECLARATION {
            if root_font_size(&a) {
                return false;
            }
            return path
                .iter()
                .enumerate()
                .all(|(i, p): (usize, &CssSyntaxNode)| match p.kind() {
                    K::CSS_FUNCTION => LENGTH_FUNCTIONS.contains(&function_name(p).as_str()),
                    // Sass arithmetic, unless a CSS math function holds it.
                    K::SCSS_BINARY_EXPRESSION => path[i..].iter().any(|f| {
                        f.kind() == K::CSS_FUNCTION
                            && MATH_FUNCTIONS.contains(&function_name(f).as_str())
                    }),
                    _ => true,
                });
        }
        path.push(a);
    }
    false
}

/// `font-size` or `font` in a rule for `html` or `:root`: there `rem` means the
/// browser's initial size, not the page's root size.
fn root_font_size(declaration: &CssSyntaxNode) -> bool {
    let property = declaration
        .descendants()
        .find(|d| d.kind() == K::CSS_GENERIC_PROPERTY)
        .and_then(|p| p.children().next())
        .is_some_and(|name| {
            let name = name.text_trimmed().to_string();
            name.eq_ignore_ascii_case("font-size") || name.eq_ignore_ascii_case("font")
        });
    property
        && declaration
            .ancestors()
            .find(|a| {
                matches!(
                    a.kind(),
                    K::CSS_QUALIFIED_RULE | K::CSS_NESTED_QUALIFIED_RULE
                )
            })
            .and_then(|rule| rule.children().next())
            .is_some_and(|selector| {
                let text = selector.text_trimmed().to_string().to_ascii_lowercase();
                text.split(',')
                    .any(|s| matches!(s.trim(), "html" | ":root"))
            })
}

// Keep quoted strings intact and never join tokens separated by comments.
fn uncommented(n: &CssSyntaxNode, src: &str) -> Option<String> {
    let range = span(n);
    let raw = &src[range.start..range.end];
    if !raw.contains("/*") && !raw.contains("//") {
        return None;
    }
    let mut text = String::new();
    let mut end = range.start;
    for token in n.descendants_tokens(biome_rowan::Direction::Next) {
        let r = token.text_trimmed_range();
        if usize::from(r.start()) > end {
            text.push(' ');
        }
        text.push_str(token.text_trimmed());
        end = r.end().into();
    }
    Some(text)
}

fn light_dark_name(n: &CssSyntaxNode) -> bool {
    n.text_trimmed()
        .to_string()
        .eq_ignore_ascii_case("light-dark")
}

fn inside_light_dark(n: &CssSyntaxNode) -> bool {
    n.ancestors()
        .skip(1)
        .filter(|a| a.kind() == K::CSS_FUNCTION)
        .filter_map(|f| f.children().next())
        .any(|name| light_dark_name(&name))
}

fn declaration_block(n: &CssSyntaxNode) -> Option<usize> {
    n.ancestors()
        .find(|a| {
            matches!(
                a.kind(),
                K::CSS_DECLARATION_OR_RULE_LIST
                    | K::CSS_DECLARATION_OR_AT_RULE_LIST
                    | K::CSS_DECLARATION_LIST
            )
        })
        .map(|list| span(&list).start)
}

/// A field must be the subject of the selector. For example, in
/// `input + label` the declaration applies to the label.
fn field_selector(mut selector: CssSyntaxNode) -> bool {
    while matches!(
        selector.kind(),
        K::CSS_COMPLEX_SELECTOR | K::CSS_RELATIVE_SELECTOR
    ) {
        let Some(right) = selector.children().last() else {
            return false;
        };
        selector = right;
    }
    let Some(tag) = selector
        .children()
        .find(|c| c.kind() == K::CSS_TYPE_SELECTOR)
    else {
        return false;
    };
    let tag = tag.text_trimmed().to_string().to_ascii_lowercase();
    if !matches!(tag.as_str(), "input" | "textarea" | "select") {
        return false;
    }
    for sub in selector
        .children()
        .filter(|n| n.kind() == K::CSS_SUB_SELECTOR_LIST)
        .flat_map(|n| n.children())
    {
        if sub.kind() == K::CSS_PSEUDO_ELEMENT_SELECTOR {
            return false;
        }
        if tag == "input" && sub.kind() == K::CSS_ATTRIBUTE_SELECTOR {
            let text = sub.text_trimmed().to_string();
            if let Some((name, value)) = text.trim_matches(['[', ']']).split_once('=')
                && name.trim().eq_ignore_ascii_case("type")
                && let Some(kind) = value.split_whitespace().next()
                && !crate::template::text_input_type(kind.trim_matches(['"', '\'']))
            {
                return false;
            }
        }
    }
    true
}

fn targets_field(property: &CssSyntaxNode) -> bool {
    property
        .ancestors()
        .find(|n| {
            matches!(
                n.kind(),
                K::CSS_QUALIFIED_RULE | K::CSS_NESTED_QUALIFIED_RULE
            )
        })
        .and_then(|rule| rule.children().next())
        .is_some_and(|selectors| selectors.children().any(field_selector))
}

/// Parse literal style attributes with the stylesheet parser so quoted strings,
/// comments and !important have the same meaning as in a style block.
pub fn inline_font_size(style: &str) -> Option<String> {
    if !style.to_ascii_lowercase().contains("font-size") {
        return None;
    }
    let src = format!("input {{{style}}}");
    let sheet = stylesheet(&src);
    let value = sheet.field_font_sizes.first()?;
    Some(src[value.start..value.end].to_owned())
}

/// Biome leaves most custom property values as tokens. Match the first
/// argument of an adjacent `var(`, skipping strings and comment trivia.
fn raw_uses(property: &CssSyntaxNode, from: usize, uses: &mut Vec<Named>) {
    let mut var_end = None;
    let mut expect_name = false;
    for token in property.descendants_tokens(biome_rowan::Direction::Next) {
        let range = token.text_trimmed_range();
        let start = usize::from(range.start());
        if start < from {
            continue;
        }
        let end = usize::from(range.end());
        let text = token.text_trimmed();
        if expect_name
            && text.starts_with("--")
            && text.len() > 2
            // Parsed functions inside SCSS interpolation have their own visit.
            && !token.parent().is_some_and(|p| p.ancestors().any(|a| a.kind() == K::CSS_FUNCTION))
        {
            uses.push(Named {
                name: text.to_owned(),
                span: Span::new(start, end),
            });
        }
        expect_name = text == "(" && var_end == Some(start);
        var_end = text.eq_ignore_ascii_case("var").then_some(end);
    }
}

/// Parse `src` and collect its [`Stylesheet`] facts.
pub fn stylesheet(src: &str) -> Stylesheet {
    stylesheet_as(src, false)
}

/// [`stylesheet`], for a file (or `lang`) that is CSS or Sass.
pub fn stylesheet_as(src: &str, sass: bool) -> Stylesheet {
    crate::catch_panic(|| stylesheet_inner(src, sass)).unwrap_or_else(|| Stylesheet {
        errors: vec![crate::parser_crashed()],
        ..Default::default()
    })
}

fn stylesheet_inner(src: &str, sass: bool) -> Stylesheet {
    let parse = parse_as(src, sass);
    let mut out = Stylesheet {
        errors: parse
            .diagnostics()
            .iter()
            .map(|d| SyntaxError {
                message: d.message.to_string(),
                span: d
                    .span()
                    .map(|r| Span::new(r.start().into(), r.end().into())),
            })
            .collect(),
        ..Stylesheet::default()
    };
    // Require a unique definition in the stylesheet and the same declaration
    // block as the use. We cannot infer inheritance across selectors.
    let mut themed = std::collections::BTreeMap::new();
    let mut nested_vars = Vec::new();
    // In a single declaration list the last equally important size wins.
    let mut sizes = std::collections::BTreeMap::new();
    for n in parse.syntax().descendants() {
        match n.kind() {
            K::CSS_DECLARATION => out.declaration_spans.push(span(&n)),
            K::CSS_AT_RULE => {
                let mut header = span(&n);
                if let Some(token) = n
                    .descendants_tokens(biome_rowan::Direction::Next)
                    .find(|t| matches!(t.text_trimmed(), "{" | ";"))
                {
                    header.end = token.text_trimmed_range().start().into();
                }
                header.end = header.start + src[header.start..header.end].trim_end().len();
                out.at_rules.push(header);
            }
            K::SCSS_USE_AT_RULE | K::SCSS_FORWARD_AT_RULE | K::SCSS_IMPORT_AT_RULE => {
                let kind = match n.kind() {
                    K::SCSS_USE_AT_RULE => "use",
                    K::SCSS_FORWARD_AT_RULE => "forward",
                    _ => "import",
                };
                let strings = n
                    .descendants()
                    .filter(|d| d.kind() == K::CSS_STRING)
                    .filter(|d| d.ancestors().all(|a| a.kind() != K::CSS_URL_FUNCTION));
                // `@use` and `@forward` have one URL; `@import` a list.
                for s in strings.take(if kind == "import" { usize::MAX } else { 1 }) {
                    let text = s.text_trimmed().to_string();
                    out.imports.push(Import {
                        kind,
                        url: text.trim_matches(['"', '\'']).to_string(),
                        span: span(&s),
                    });
                }
            }
            K::CSS_REGULAR_DIMENSION => {
                // The initial value of an `@property` must not depend on a font
                // size, so there is no `rem` to use.
                if n.ancestors().any(|a| a.kind() == K::CSS_PROPERTY_AT_RULE) {
                    continue;
                }
                let text = n.text_trimmed().to_string();
                if text.len() > 2 && text[text.len() - 2..].eq_ignore_ascii_case("px") {
                    out.px.push(Px {
                        span: span(&n),
                        number: text[..text.len() - 2].to_string(),
                        property: property(&n),
                        convertible: convertible(&n),
                    });
                }
            }
            K::CSS_GENERIC_PROPERTY => {
                let Some(name) = n.children().next() else {
                    continue;
                };
                let text = name.text_trimmed().to_string();
                // A declaration in a query (`@container style(--x: 1)`) tests a value.
                let in_query = n
                    .ancestors()
                    .any(|a| format!("{:?}", a.kind()).contains("QUERY"));
                let browser_default = n.children().nth(1).is_some_and(|value| {
                    ["100%", "16px", "1rem"].contains(&value.text_trimmed().to_string().as_str())
                });
                if !in_query && !browser_default && n.parent().is_some_and(|d| root_font_size(&d)) {
                    out.sets_root_font_size = true;
                }
                if text.eq_ignore_ascii_case("font-size")
                    && !in_query
                    && let Some(block) = declaration_block(&n)
                    && targets_field(&n)
                    && let Some(value) = n.children().nth(1)
                {
                    let important = n.parent().is_some_and(|d| {
                        d.children()
                            .any(|c| c.kind() == K::CSS_DECLARATION_IMPORTANT)
                    });
                    if important || !matches!(sizes.get(&block), Some((true, _))) {
                        sizes.insert(block, (important, span(&value)));
                    }
                }
                let dashed = matches!(
                    name.kind(),
                    K::CSS_DASHED_IDENTIFIER | K::SCSS_INTERPOLATED_DASHED_IDENTIFIER
                );
                if !dashed
                    && !in_query
                    && let Some(block) = declaration_block(&n)
                {
                    if n.ancestors().any(|a| a.kind() == K::CSS_FONT_FACE_AT_RULE) {
                        continue;
                    }
                    out.declarations.push(Declaration {
                        uncommented: uncommented(&n, src),
                        block,
                        span: span(&n),
                        in_keyframes: n.ancestors().any(|a| a.kind() == K::CSS_KEYFRAMES_AT_RULE),
                    });
                }
                if dashed && !in_query {
                    // Biome keeps custom property values as raw tokens. Look only
                    // at the beginning of a parsed declaration, never inside strings.
                    let value = &src[span(&name).end..span(&n).end];
                    let pair = value
                        .trim_start()
                        .strip_prefix(':')
                        .and_then(|v| v.trim_start().get(.."light-dark(".len()))
                        .is_some_and(|v| v.eq_ignore_ascii_case("light-dark("));
                    themed
                        .entry(text.clone())
                        .and_modify(|v| *v = None)
                        .or_insert_with(|| if pair { declaration_block(&n) } else { None });
                    if value.contains('(') {
                        raw_uses(&n, span(&name).end, &mut out.uses);
                    }
                    out.defines.push(Named {
                        name: text,
                        span: span(&name),
                    });
                } else if text.starts_with("transition") || text.starts_with("animation") {
                    out.motion.push(Named {
                        name: text,
                        span: span(&n),
                    });
                }
            }
            K::CSS_FUNCTION => {
                let mut kids = n.children();
                let Some(name) = kids.next() else { continue };
                if light_dark_name(&name) && inside_light_dark(&n) {
                    out.nested_light_dark.push(span(&n));
                }
                if src[span(&name).start..span(&name).end].eq_ignore_ascii_case("var")
                    && let Some(arg) = kids.next().and_then(|params| {
                        params.descendants().find(|d| {
                            matches!(
                                d.kind(),
                                K::CSS_DASHED_IDENTIFIER | K::SCSS_INTERPOLATED_DASHED_IDENTIFIER
                            )
                        })
                    })
                {
                    let property = arg.text_trimmed().to_string();
                    if inside_light_dark(&n)
                        && src[span(&n).start..span(&arg).start]
                            .trim_end()
                            .eq_ignore_ascii_case("var(")
                        && let Some(block) = declaration_block(&n)
                    {
                        nested_vars.push((property.clone(), block, span(&n)));
                    }
                    out.uses.push(Named {
                        name: property,
                        span: span(&arg),
                    });
                }
            }
            K::CSS_PSEUDO_CLASS_SELECTOR if n.text_trimmed() == ":hover" => {
                // The selector list and block of the rule this `:hover` is in.
                let Some(rule) = n.ancestors().find(|a| {
                    matches!(
                        a.kind(),
                        K::CSS_QUALIFIED_RULE | K::CSS_NESTED_QUALIFIED_RULE
                    )
                }) else {
                    continue;
                };
                let mut kids = rule.children();
                let (Some(selector), Some(block)) = (kids.next(), kids.next()) else {
                    continue;
                };
                let properties = block
                    .children()
                    .flat_map(|list| list.children())
                    .filter_map(|decl| {
                        decl.descendants()
                            .find(|d| d.kind() == K::CSS_GENERIC_PROPERTY)
                            .filter(|p| {
                                // Directly in this block, not in a nested rule.
                                p.ancestors()
                                    .find(|a| a.kind() == K::CSS_DECLARATION_OR_RULE_BLOCK)
                                    .is_some_and(|b| b == block)
                            })
                            .and_then(|p| {
                                Some(Named {
                                    name: p.children().next()?.text_trimmed().to_string(),
                                    span: span(&p),
                                })
                            })
                    })
                    .collect();
                let scrollbar = selector.children().all(|one| {
                    one.descendants().any(|d| {
                        d.kind() == K::CSS_PSEUDO_ELEMENT_SELECTOR
                            && d.text_trimmed()
                                .to_string()
                                .starts_with("::-webkit-scrollbar")
                    })
                });
                let s = span(&selector);
                if out.hover_rules.last().is_none_or(|h| h.span != s) {
                    out.hover_rules.push(HoverRule {
                        span: s,
                        properties,
                        scrollbar,
                    });
                }
            }
            K::CSS_QUERY_FEATURE_PLAIN | K::CSS_QUERY_FEATURE_BOOLEAN => {
                out.media_hover_none |= is_media_feature(&n, "hover", Some("none"));
                out.media_reduced_motion |= is_media_feature(&n, "prefers-reduced-motion", None);
            }
            _ => {}
        }
    }
    // A single value can mix raw tokens and parsed SCSS interpolation.
    out.uses.sort_unstable_by_key(|u| u.span.start);
    out.field_font_sizes
        .extend(sizes.into_values().map(|(_, span)| span));
    for (name, block, range) in nested_vars {
        if themed.get(&name) == Some(&Some(block)) {
            out.nested_light_dark.push(range);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_context_takes_any_selector() {
        let src = ":host-context(.a .b:not(.c)) .d { gap: 4px; }";
        let s = stylesheet(src);
        assert!(s.errors.is_empty(), "{:?}", s.errors);
        assert_eq!(&src[s.px[0].span.start..s.px[0].span.end], "4px");
        assert!(
            !stylesheet(":host-context(.a .b { gap: 4px; }")
                .errors
                .is_empty()
        );
    }

    #[test]
    fn scss_parses_and_recovers() {
        assert!(!super::parse("@use 'sass:math';\n.a { width: math.div(4px, 2); }\n").has_errors());
        assert!(super::parse(".a { color: var(--x;\n}\n.b { gap: 1px; }\n").has_errors());
        // Tailwind directives, as in Bitwarden's stylesheets.
        assert!(
            !super::parse(".a { @apply tw-bg-background tw-p-2; }\n@tailwind base;\n").has_errors()
        );
        assert!(!super::parse(".a {\n  @apply w-4 #{!important};\n}\n").has_errors());
        let src = ".a { color: red #{!important}; }\n.b { @apply w-4; }\n";
        let span = super::stylesheet(src).declaration_spans[0];
        assert_eq!(&src[span.start..span.end], "color: red #{!important}");
        // CSS Modules, Vue and Svelte selectors.
        assert!(!super::parse(":global(.dark) .a, .b :deep(> p) { gap: 1px; }\n").has_errors());
        for (src, header) in [
            (
                ".a { @mixin smaller-than $size { gap: 1px; } }",
                "@mixin smaller-than $size",
            ),
            (
                ".a { @mixin larger-than 500px { gap: 1px; } }",
                "@mixin larger-than 500px",
            ),
            (".a { :deep() { gap: 1px; } }", ""),
            (".a { filter: alpha(opacity=0); gap: 1px; }", ""),
            (
                ".a { @-moz-document url-prefix() { gap: 1px; } }",
                "@-moz-document url-prefix()",
            ),
            (
                ".a::highlight(x-#{$n}), .b::highlight(#{$n}-y) { gap: 1px; }",
                "",
            ),
        ] {
            let sheet = super::stylesheet(src);
            assert!(sheet.errors.is_empty(), "{src}: {:?}", sheet.errors);
            assert_eq!(sheet.px.len(), 1, "{src}");
            let at = sheet.at_rules.first().map_or("", |s| &src[s.start..s.end]);
            assert_eq!(at, header);
        }
        // Comments and strings are not code, and a name needs no space after it.
        for src in [
            "// See the @mixin below.\n.a { gap: 5px; }\n.b { filter: alpha(opacity=0); }",
            "/* The @mixin we use */ .a { gap: 5px; }\n.b { filter: alpha(opacity=0); }",
            ".a { content: '@mixin x y'; gap: 5px; }\n.b { filter: alpha(opacity=0); }",
            "/* ::highlight(#{ */ .a { gap: 5px; }\n.b { filter: alpha(opacity=0); }",
            "@mixin foo{gap: 5px}\n.b :deep(){gap:1rem}",
        ] {
            let sheet = super::stylesheet(src);
            assert!(sheet.errors.is_empty(), "{src}: {:?}", sheet.errors);
            assert_eq!(sheet.px.len(), 1, "{src}");
        }
        let sass = "@mixin foo $a { gap: $a; }";
        assert!(super::stylesheet(sass).errors.is_empty());
        assert!(!super::stylesheet_as(sass, true).errors.is_empty());
        for bad in [".a { @mixin x $y; } }", ".a { :deep( { gap: 1px; } }"] {
            assert!(super::parse(bad).has_errors(), "{bad}");
        }
        assert!(!super::parse("@reference './app.css';\n@source '../lib';\n").has_errors());
        // Tailwind mode would reject this Sass.
        let comment = "// do not use @apply here\n@forward 'typography' as type-*;\n";
        assert!(!super::parse(comment).has_errors());
        assert!(!super::parse("@forward 'typography' as type-*;\n").has_errors());
    }

    #[test]
    fn custom_property_references_keep_source_order_and_exact_spans() {
        let src = r#".é {
            --a: var(--op-typo);
            --b: light-dark(var(--op-light), var(--op-ok));
            --c: calc(1px + var(--op-size));
            --d: var(--op-color, red);
            --e: var(--op-ok, var(--op-fallback));
            --f: { a: var(--op-object) };
            --g: "var(--op-string)" /* var(--op-comment) */;
            --h: var(--op-#{$name});
            --i: #{var(--op-interpolated)};
            --upper: VAR(--op-upper);
            --j: var (--op-space);
            --k: var/**/(--op-gap);
            --l: var( /* ok */ --op-spaced );
            --m: #{var(--op-first)} var(--op-second);
        }"#;
        let sheet = stylesheet(src);
        let names: Vec<_> = sheet
            .uses
            .iter()
            .map(|u| {
                assert_eq!(&src[u.span.start..u.span.end], u.name);
                u.name.as_str()
            })
            .collect();
        assert_eq!(
            names,
            [
                "--op-typo",
                "--op-light",
                "--op-ok",
                "--op-size",
                "--op-color",
                "--op-ok",
                "--op-fallback",
                "--op-object",
                "--op-",
                "--op-interpolated",
                "--op-upper",
                "--op-spaced",
                "--op-first",
                "--op-second",
            ]
        );
        assert!(
            sheet
                .uses
                .windows(2)
                .all(|pair| pair[0].span.end <= pair[1].span.start)
        );
    }

    #[test]
    fn collects_facts() {
        let src = "@use './a' as b;\n@import 'c', 'd';\n\
                   .a { padding: 4px -2px; &:hover .b { opacity: 1; .n { color: red; } } transition: x 1s; }\n\
                   @media (hover: none) and (prefers-reduced-motion: reduce) and (min-width: 600px) {\n\
                   .c { --op-x: 1px; color: var(--op-y, var(--op-z)); } }\n";
        let s = stylesheet(src);
        let text = |sp: Span| &src[sp.start..sp.end];
        assert!(s.errors.is_empty(), "{:?}", s.errors);
        let imports: Vec<_> = s.imports.iter().map(|i| (i.kind, i.url.as_str())).collect();
        assert_eq!(imports, [("use", "./a"), ("import", "c"), ("import", "d")]);
        let px: Vec<_> =
            s.px.iter()
                .map(|p| (text(p.span), p.number.as_str(), p.convertible))
                .collect();
        assert_eq!(
            px,
            [
                ("4px", "4", true),
                ("-2px", "-2", true),
                ("600px", "600", false),
                ("1px", "1", true)
            ]
        );
        assert_eq!(s.defines[0].name, "--op-x");
        let uses: Vec<_> = s.uses.iter().map(|u| u.name.as_str()).collect();
        assert_eq!(uses, ["--op-y", "--op-z"]);
        assert_eq!(s.hover_rules.len(), 1);
        assert_eq!(text(s.hover_rules[0].span), "&:hover .b");
        assert_eq!(s.hover_rules[0].properties.len(), 1);
        assert_eq!(text(s.hover_rules[0].properties[0].span), "opacity: 1");
        assert_eq!(s.motion[0].name, "transition");
        assert!(s.media_hover_none && s.media_reduced_motion);
        assert!(!stylesheet("@media (hover: hover) { a { b: c } }").media_hover_none);
    }

    #[test]
    fn property_initial_values_and_root_sizes() {
        let px = "@property --a { syntax: '<length>'; inherits: true; initial-value: 8px; }";
        assert!(stylesheet(px).px.is_empty());
        for (src, sets) in [
            ("html { font-size: 62.5%; }", true),
            (":root { font: 62.5%/1 x; }", true),
            ("html { font-size: 100%; }", false),
            (".a { font: 62.5%/1 x; }", false),
        ] {
            assert_eq!(stylesheet(src).sets_root_font_size, sets, "{src}");
        }
    }

    #[test]
    fn px_is_convertible_only_where_rem_means_the_same() {
        let src = ".b { w: $a + 8px; h: calc(100% - 8px); m: math.div(8px, 2); p: rem(4px) 2px;\n\
                   t: translateY(-2px); x: min(0px, 1vw); --g: 0px; font-size: 12px; }\n\
                   html { font-size: 10px; } :root, .x { font-size: 10px; } .y { font-size: 10px; }\n\
                   @media (min-width: 600px) { .c { top: 1px; } }\n";
        let s = stylesheet(src);
        let got: Vec<_> =
            s.px.iter()
                .map(|p| (&src[p.span.start..p.span.end], p.convertible))
                .collect();
        assert_eq!(
            got,
            [
                ("8px", false),
                ("8px", true),
                ("8px", false),
                ("4px", false),
                ("2px", true),
                ("-2px", true),
                ("0px", true),
                ("0px", true),
                ("12px", true),
                ("10px", false),
                ("10px", false),
                ("10px", true),
                ("600px", false),
                ("1px", true),
            ]
        );
    }
}
