//! Angular template candidates.
//!
//! Each adapter writes facts into a [`Sink`]. For a `.ts` file the adapter
//! runs on every inline `template:` string (found with oxc) and shifts the
//! positions back into the `.ts` file, with a `tpl-` prefix on each kind.

use super::{Candidate, Language, LineIndex, Output, Sink, TemplateOutcome};
use std::path::Path;

pub fn candidates() -> Vec<Candidate> {
    vec![
        Candidate {
            language: Language::Template,
            name: "tree-sitter-angular",
            krate: "tree-sitter-angular",
            tree: true,
            parse: |s| ts_parse_only(tree_sitter_angular::language(), s),
            facts: |p, s| {
                run(p, s, |src, sink| {
                    ts_template(tree_sitter_angular::language(), src, sink)
                })
            },
        },
        Candidate {
            language: Language::Template,
            name: "tree-sitter-angular-html",
            krate: "tree-sitter-angular-html",
            tree: true,
            parse: |s| ts_parse_only(tree_sitter_angular_html::LANGUAGE.into(), s),
            facts: |p, s| {
                run(p, s, |src, sink| {
                    ts_template(tree_sitter_angular_html::LANGUAGE.into(), src, sink)
                })
            },
        },
        Candidate {
            language: Language::Template,
            name: "biome_html_parser (angular)",
            krate: "biome_html_parser",
            tree: true,
            parse: biome_parse_only,
            facts: |p, s| run(p, s, biome_template),
        },
        Candidate {
            language: Language::Template,
            name: "swc_html_parser",
            krate: "swc_html_parser",
            tree: true,
            parse: swc_parse_only,
            facts: |p, s| run(p, s, swc_template),
        },
        Candidate {
            language: Language::Template,
            name: "markup_fmt (angular)",
            krate: "markup_fmt",
            tree: false,
            parse: markup_parse_only,
            // No tree (`tree: false`): the harness shows n/a for facts and
            // recovery, and uses this result only for acceptance.
            facts: |p, s| run(p, s, |src, _| (!markup_parse_only(src), false)),
        },
    ]
}

/// Run a template adapter on an `.html` file, or on every inline template of
/// a `.ts` file (one [`TemplateOutcome`] each). The adapter returns
/// `(error, failed)`.
fn run(path: &Path, src: &str, f: impl Fn(&str, &mut Sink) -> (bool, bool)) -> Output {
    let index = LineIndex::new(src);
    if path.extension().is_some_and(|e| e == "ts") {
        let mut out = Output::default();
        for tpl in super::ts::inline_templates(src) {
            let mut sink = Sink::new(&index, tpl.start, "tpl-");
            let (error, failed) = f(&tpl.text, &mut sink);
            out.error |= error;
            out.failed |= failed;
            out.templates.push(TemplateOutcome { error, failed });
            out.facts.extend(sink.facts);
        }
        out
    } else {
        let mut sink = Sink::new(&index, 0, "");
        let (error, failed) = f(src, &mut sink);
        Output {
            facts: sink.facts,
            error,
            failed,
            templates: Vec::new(),
        }
    }
}

fn split_attr(text: &str) -> (&str, Option<&str>) {
    match text.split_once('=') {
        Some((n, v)) => {
            let v = v.trim();
            let v = v.strip_prefix(['"', '\'']).unwrap_or(v);
            let v = v.strip_suffix(['"', '\'']).unwrap_or(v);
            (n.trim(), Some(v))
        }
        None => (text.trim(), None),
    }
}

// ------------------------------------------------------------ tree-sitter

fn ts_parse(lang: tree_sitter::Language, src: &str) -> Option<tree_sitter::Tree> {
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&lang).ok()?;
    parser.parse(src, None)
}

fn ts_parse_only(lang: tree_sitter::Language, src: &str) -> bool {
    ts_parse(lang, src).is_some_and(|t| !t.root_node().has_error())
}

fn ts_template(lang: tree_sitter::Language, src: &str, sink: &mut Sink) -> (bool, bool) {
    let Some(tree) = ts_parse(lang, src) else {
        return (true, true);
    };
    let root = tree.root_node();
    let mut cursor = root.walk();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        let text = &src[node.byte_range()];
        match node.kind() {
            "start_tag" | "self_closing_tag" => {
                let mut name = None;
                for child in node.named_children(&mut cursor) {
                    let ct = &src[child.byte_range()];
                    if child.kind() == "tag_name" {
                        name = Some(ct);
                    } else if !child.is_extra() {
                        let (n, v) = split_attr(ct);
                        sink.attr(n, v, child.start_byte());
                    }
                }
                if let Some(name) = name {
                    sink.add("element", name, node.start_byte());
                }
            }
            "icu_expression" => {
                // The type is the ICU's own child token, not any nested text.
                let mut c = node.walk();
                let ty = node
                    .named_children(&mut c)
                    .find(|n| matches!(n.kind(), "icu_clause" | "icu_type"))
                    .map(|n| src[n.byte_range()].trim());
                if let Some(ty) = ty {
                    sink.add("icu", ty, node.start_byte());
                }
            }
            _ if !node.is_named() && text.starts_with('@') => {
                // "@if" as one token, or "@" followed by a keyword token.
                // Sink::block accepts only real block keywords.
                let kw = if text.len() > 1 {
                    Some(&text[1..])
                } else {
                    node.next_sibling().map(|n| &src[n.byte_range()])
                };
                if let Some(kw) = kw {
                    sink.block(kw, node.start_byte());
                }
            }
            _ => {}
        }
        let children: Vec<_> = node.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev());
    }
    (root.has_error(), false)
}

// ------------------------------------------------------------ biome

fn biome_parse(src: &str) -> biome_html_parser::HtmlParse {
    let source = biome_languages::html::HtmlFileSource::angular();
    biome_html_parser::parse_html(src, biome_html_parser::HtmlParserOptions::from(&source))
}

fn biome_parse_only(src: &str) -> bool {
    !biome_parse(src).has_errors()
}

fn biome_template(src: &str, sink: &mut Sink) -> (bool, bool) {
    use biome_html_syntax::HtmlSyntaxKind as K;
    let parse = biome_parse(src);
    let root = parse.syntax();
    for node in root.descendants() {
        match node.kind() {
            K::HTML_OPENING_ELEMENT | K::HTML_SELF_CLOSING_ELEMENT => {
                let start = usize::from(node.text_trimmed_range().start());
                let name = node
                    .children()
                    .find(|c| {
                        matches!(
                            c.kind(),
                            K::HTML_TAG_NAME | K::HTML_COMPONENT_NAME | K::HTML_MEMBER_NAME
                        )
                    })
                    .map(|c| c.text_trimmed().to_string());
                if let Some(name) = name {
                    sink.add("element", &name, start);
                }
            }
            K::HTML_ATTRIBUTE_LIST => {
                for attr in node.children() {
                    let text = attr.text_trimmed().to_string();
                    let (n, v) = split_attr(&text);
                    sink.attr(n, v, usize::from(attr.text_trimmed_range().start()));
                }
            }
            _ => {}
        }
    }
    (parse.has_errors(), false)
}

// ------------------------------------------------------------ swc_html

/// Parse as an HTML fragment in a `<body>` context: a template is a
/// fragment, not a document, so there is no doctype error.
fn swc_parse(src: &str) -> (Option<swc_html_ast::DocumentFragment>, bool) {
    use swc_common::{BytePos, DUMMY_SP, input::StringInput};
    use swc_html_ast::{DocumentMode, Element, Namespace};
    let input = StringInput::new(src, BytePos(1), BytePos(1 + src.len() as u32));
    let lexer = swc_html_parser::lexer::Lexer::new(input);
    let config = swc_html_parser::parser::ParserConfig {
        allow_self_closing: true,
        ..Default::default()
    };
    let mut parser = swc_html_parser::parser::Parser::new(lexer, config);
    let body = Element {
        span: DUMMY_SP,
        tag_name: "body".into(),
        namespace: Namespace::HTML,
        attributes: vec![],
        children: vec![],
        content: None,
        is_self_closing: false,
    };
    let fragment = parser.parse_document_fragment(body, DocumentMode::NoQuirks, None);
    let errors = !parser.take_errors().is_empty();
    match fragment {
        Ok(d) => (Some(d), errors),
        Err(_) => (None, true),
    }
}

fn swc_parse_only(src: &str) -> bool {
    let (d, e) = swc_parse(src);
    d.is_some() && !e
}

fn swc_template(src: &str, sink: &mut Sink) -> (bool, bool) {
    use swc_html_ast::Child;
    let (doc, error) = swc_parse(src);
    let Some(doc) = doc else { return (true, true) };
    // Spans start at BytePos(1); 0 is swc's dummy span (inserted nodes).
    fn walk(children: &[Child], sink: &mut Sink) {
        for child in children {
            if let Child::Element(el) = child {
                if el.span.lo.0 > 0 {
                    sink.add("element", &el.tag_name, el.span.lo.0 as usize - 1);
                    for a in el.attributes.iter().filter(|a| a.span.lo.0 > 0) {
                        let name = a.raw_name.as_ref().unwrap_or(&a.name);
                        sink.attr(name, a.value.as_deref(), a.span.lo.0 as usize - 1);
                    }
                }
                walk(&el.children, sink);
                if let Some(content) = &el.content {
                    walk(&content.children, sink);
                }
            }
        }
    }
    walk(&doc.children, sink);
    (error, false)
}

/// Control: plain HTML must parse with no error.
pub fn swc_accepts_plain_html() -> bool {
    swc_parse_only("<p>Hello</p>")
}

// ------------------------------------------------------------ markup_fmt

fn markup_parse_only(src: &str) -> bool {
    markup_fmt::format_text(
        src,
        markup_fmt::Language::Angular,
        &Default::default(),
        |code, _| Ok(code.into()),
    )
    .is_ok()
}
