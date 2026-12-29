//! Shared script and style handling for single-file components.
use crate::template::{Template, opening_tag, span};
use crate::{SyntaxError, scss, typescript};
use biome_html_syntax::HtmlSyntaxKind as K;

#[derive(Default)]
pub struct Component {
    pub template: Template,
    pub script: typescript::Module,
    pub styles: Option<scss::Stylesheet>,
    pub errors: Vec<SyntaxError>,
}

pub(crate) fn parse(src: &str, source: biome_languages::html::HtmlFileSource) -> Component {
    crate::catch_panic(|| parse_inner(src, source)).unwrap_or_else(|| Component {
        errors: vec![crate::parser_crashed()],
        ..Default::default()
    })
}

fn parse_inner(src: &str, source: biome_languages::html::HtmlFileSource) -> Component {
    let parse = |src: &str| {
        biome_html_parser::parse_html(src, biome_html_parser::HtmlParserOptions::from(&source))
    };
    let mut tree = parse(src);
    let mut out = Component::default();
    if tree.has_errors() {
        // Same length as `src`, so spans fit. Text is always read from `src`.
        let (text, hidden) = if source.is_svelte() {
            crate::svelte::mask(src)
        } else {
            (crate::vue::mask(src), Vec::new())
        };
        let masked = parse(&text);
        if masked.diagnostics().len() < tree.diagnostics().len() {
            tree = masked;
            out.template.expressions = hidden;
        }
    }
    out.errors
        .extend(tree.diagnostics().iter().map(|d| SyntaxError {
            message: d.message.to_string(),
            span: d.span().map(span),
        }));

    // Only direct children are SFC blocks. A nested <template> is a real tag.
    for block in tree
        .syntax()
        .children()
        .filter(|n| n.kind() == K::HTML_ELEMENT_LIST)
        .flat_map(|list| list.children())
    {
        let tag = block
            .children()
            .find(|n| n.kind() == K::HTML_OPENING_ELEMENT)
            .and_then(|n| opening_tag(&n, src));
        // Svelte markup is at the root, unlike Vue's template wrapper.
        if source.is_svelte()
            && !(block.kind() == K::HTML_ELEMENT
                && tag
                    .as_ref()
                    .is_some_and(|t| matches!(t.name.as_str(), "script" | "style")))
        {
            crate::svelte::collect_template(&block, src, &mut out);
            continue;
        }
        let Some(tag) = tag else { continue };
        let Some(body) = block.children().find(|n| n.kind() == K::HTML_ELEMENT_LIST) else {
            continue;
        };
        let lang = tag
            .attr("lang")
            .and_then(|a| a.value.as_deref())
            .unwrap_or("");
        let range = span(body.text_trimmed_range());
        match (tag.name.as_str(), lang) {
            ("template", "" | "html") => {
                crate::vue::collect_template(&body, src, &mut out.template)
            }
            ("script", "" | "js" | "ts" | "jsx" | "tsx") => {
                let ext = if matches!(lang, "" | "js") {
                    "mjs"
                } else {
                    lang
                };
                let module = typescript::module_for_extension(&src[range.start..range.end], ext);
                out.add_script(module, range.start);
            }
            ("style", "" | "css" | "scss") => {
                let sheet = scss::stylesheet_as(&src[range.start..range.end], lang == "scss");
                out.add_style(sheet, range.start);
            }
            // Custom blocks can contain JSON, Markdown or other non-HTML text.
            _ => out.errors.retain(|e| {
                !e.span
                    .is_some_and(|s| (range.start..range.end).contains(&s.start))
            }),
        }
    }
    out
}

impl Component {
    // Parse blocks separately so comments and malformed syntax cannot
    // leak from one stylesheet to the next. Rules see the file's combined facts.
    fn add_style(&mut self, sheet: scss::Stylesheet, offset: usize) {
        let styles = self.styles.get_or_insert_with(Default::default);
        macro_rules! append_shifted {
            ($field:ident) => {
                styles
                    .$field
                    .extend(sheet.$field.into_iter().map(|mut item| {
                        item.span = item.span.shift(offset);
                        item
                    }));
            };
        }
        append_shifted!(imports);
        append_shifted!(defines);
        append_shifted!(uses);
        append_shifted!(motion);
        styles
            .declarations
            .extend(sheet.declarations.into_iter().map(|mut d| {
                d.block += offset;
                d.span = d.span.shift(offset);
                d
            }));
        styles
            .nested_light_dark
            .extend(sheet.nested_light_dark.into_iter().map(|s| s.shift(offset)));
        styles
            .field_font_sizes
            .extend(sheet.field_font_sizes.into_iter().map(|s| s.shift(offset)));
        styles
            .at_rules
            .extend(sheet.at_rules.into_iter().map(|s| s.shift(offset)));
        styles
            .declaration_spans
            .extend(sheet.declaration_spans.into_iter().map(|s| s.shift(offset)));
        append_shifted!(px);
        styles
            .hover_rules
            .extend(sheet.hover_rules.into_iter().map(|mut h| {
                h.span = h.span.shift(offset);
                for p in &mut h.properties {
                    p.span = p.span.shift(offset);
                }
                h
            }));
        styles.sets_root_font_size |= sheet.sets_root_font_size;
        styles.media_hover_none |= sheet.media_hover_none;
        styles.media_reduced_motion |= sheet.media_reduced_motion;
        for mut error in sheet.errors {
            error.span = Some(error.span.unwrap_or_default().shift(offset));
            self.errors.push(error);
        }
    }

    fn add_script(&mut self, mut m: typescript::Module, offset: usize) {
        if let Some(mut error) = m.syntax_error {
            error.span = Some(error.span.unwrap_or_default().shift(offset));
            self.errors.push(error);
        }
        for item in &mut m.imports {
            item.span = item.span.shift(offset);
        }
        for call in &mut m.calls {
            call.span = call.span.shift(offset);
        }
        for mut el in m.jsx_elements {
            el.span = el.span.shift(offset);
            el.jsx_group = el.jsx_group.map(|start| start + offset);
            el.parent_start = el.parent_start.map(|start| start + offset);
            for attr in &mut el.attrs {
                attr.span = attr.span.shift(offset);
                attr.value_span = attr.value_span.map(|s| s.shift(offset));
            }
            self.template.elements.push(el);
        }
        self.script.property_names.extend(
            m.property_names
                .into_iter()
                .map(|(start, role)| (start + offset, role)),
        );
        for px in &mut m.style_px {
            px.span = px.span.shift(offset);
        }
        self.script.style_px.extend(m.style_px);
        self.script.imports.extend(m.imports);
        self.script.calls.extend(m.calls);
        self.script
            .members
            .extend(m.members.into_iter().map(|(span, mut member)| {
                member.object = member.object.map(|s| s.shift(offset));
                (span.shift(offset), member)
            }));
        self.script
            .literals
            .extend(m.literals.into_iter().map(|s| s.shift(offset)));
        self.script
            .component_styles
            .extend(m.component_styles.into_iter().map(|s| s.shift(offset)));
        self.script
            .strings
            .extend(m.strings.into_iter().map(|s| s.shift(offset)));
    }
}
