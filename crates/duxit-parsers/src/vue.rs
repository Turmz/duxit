//! Vue single-file components. Biome owns the block boundaries and Vue
//! directives. Every returned span is relative to the original .vue file.
use crate::template::{Template, opening_tag, span};
use crate::{SyntaxError, scss, typescript};
use biome_html_syntax::{HtmlSyntaxKind as K, HtmlSyntaxNode};

#[derive(Default)]
pub struct Component {
    pub template: Template,
    pub script: typescript::Module,
    pub styles: Option<scss::Stylesheet>,
    pub errors: Vec<SyntaxError>,
}

pub fn parse(src: &str) -> Component {
    let source = biome_languages::html::HtmlFileSource::vue();
    let tree =
        biome_html_parser::parse_html(src, biome_html_parser::HtmlParserOptions::from(&source));
    let mut out = Component::default();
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
        .filter(|n| n.kind() == K::HTML_ELEMENT)
    {
        let Some(tag) = block
            .children()
            .find(|n| n.kind() == K::HTML_OPENING_ELEMENT)
            .and_then(|n| opening_tag(&n))
        else {
            continue;
        };
        let Some(body) = block.children().find(|n| n.kind() == K::HTML_ELEMENT_LIST) else {
            continue;
        };
        let lang = tag
            .attr("lang")
            .and_then(|a| a.value.as_deref())
            .unwrap_or("");
        let range = span(body.text_trimmed_range());
        match (tag.name.as_str(), lang) {
            ("template", "" | "html") => collect_template(&body, &mut out.template),
            ("script", "" | "js" | "ts" | "jsx" | "tsx") => {
                let ext = if lang.is_empty() { "js" } else { lang };
                let module = typescript::module_for_extension(&src[range.start..range.end], ext);
                out.add_script(module, range.start);
            }
            ("style", "" | "css" | "scss") => {
                let sheet = scss::stylesheet(&src[range.start..range.end]);
                out.add_style(sheet, range.start);
            }
            _ => {}
        }
    }
    out
}

fn collect_template(body: &HtmlSyntaxNode, template: &mut Template) {
    for node in body.descendants() {
        match node.kind() {
            // Interpolations and the right-hand expression of v-for.
            K::HTML_TEXT_EXPRESSION => template.expressions.push(span(node.text_trimmed_range())),
            K::HTML_OPENING_ELEMENT | K::HTML_SELF_CLOSING_ELEMENT => {
                let Some(mut el) = opening_tag(&node) else {
                    continue;
                };
                el.case_sensitive = true;
                for a in &el.attrs {
                    // Preserve directive names as written for attribute selectors.
                    if (a.name.starts_with([':', '@']) || a.name.starts_with("v-"))
                        && a.name != "v-for"
                        && let Some(s) = a.value_span
                    {
                        template.expressions.push(s);
                    }
                }
                template.elements.push(el);
            }
            _ => {}
        }
    }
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
        append_shifted!(px);
        append_shifted!(hover_rules);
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
            for attr in &mut el.attrs {
                attr.span = attr.span.shift(offset);
                attr.value_span = attr.value_span.map(|s| s.shift(offset));
            }
            self.template.elements.push(el);
        }
        self.script.imports.extend(m.imports);
        self.script.calls.extend(m.calls);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Span;
    #[test]
    fn component_names_and_script_errors_use_original_source() {
        let src = "<template><Input label='π' /></template>\n<script setup>const x = ;</script>";
        let c = parse(src);
        let tag = &c.template.elements[0];
        assert!(!tag.name_matches(&tag.name, "input"));
        assert_eq!(c.errors.len(), 1);
        assert_eq!(c.errors[0].span.unwrap().start, src.find(';').unwrap());
    }

    #[test]
    fn separate_scripts_and_unsupported_styles() {
        let src = r#"<script>const mod = require("module")</script>
<script setup lang="ts">const flag: boolean = enabled()</script>
<style lang="less">.skip { padding: 8px; }</style>"#;
        let c = parse(src);
        assert!(c.errors.is_empty(), "{:?}", c.errors);
        assert_eq!(c.script.imports[0].source, "module");
        assert_eq!(c.script.calls.len(), 2);
        let s = c.script.calls[1].span;
        assert_eq!(&src[s.start..s.end], "enabled()");
        assert!(c.styles.is_none());
    }

    #[test]
    fn component_facts() {
        let src = include_str!("../../../tests/vue/Picker.vue");
        let c = parse(src);
        assert!(c.errors.is_empty(), "{:?}", c.errors);
        let text = |s: Span| &src[s.start..s.end];
        assert_eq!(text(c.script.imports[0].span), "\"legacy/ui\"");
        assert!(c.script.calls.is_empty());
        let tags = &c.template.elements;
        assert_eq!(
            tags.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            ["section", "input", "template", "span", "p"]
        );
        assert_eq!(
            tags[1].attr(":checked").unwrap().value.as_deref(),
            Some("ready")
        );
        assert!(tags[1].attr("@change").is_some());
        assert_eq!(
            c.template
                .expressions
                .into_iter()
                .map(|s| text(s).trim())
                .collect::<Vec<_>>(),
            [
                "names.length",
                "ready",
                "legacy()",
                "names",
                "name",
                "names.join(\", \")"
            ]
        );
        assert_eq!(
            c.styles
                .unwrap()
                .px
                .iter()
                .map(|p| text(p.span))
                .collect::<Vec<_>>(),
            ["16px", "8px"]
        );
    }
}
