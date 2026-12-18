//! Svelte markup, including expressions embedded in block headers and props.
pub use crate::component::Component;
use crate::template::{Names, Template, opening_tag, span};
use crate::typescript;
use biome_html_syntax::{HtmlSyntaxKind as K, HtmlSyntaxNode};

pub fn parse(src: &str) -> Component {
    crate::component::parse(src, biome_languages::html::HtmlFileSource::svelte())
}

pub(crate) fn collect_template(block: &HtmlSyntaxNode, src: &str, out: &mut Template) {
    for node in block.descendants() {
        match node.kind() {
            // Biome separates each/await expressions from their bindings.
            K::HTML_TEXT_EXPRESSION => {
                let mut s = span(node.text_trimmed_range());
                let text = &src[s.start..s.end];
                if let Some(spread) = text.trim_start().strip_prefix("...") {
                    s.start = s.end - spread.len();
                }
                out.expressions.push(s);
            }
            K::HTML_OPENING_ELEMENT | K::HTML_SELF_CLOSING_ELEMENT => {
                let Some(mut el) = opening_tag(&node) else {
                    continue;
                };
                el.names = Names::Exact;
                el.attrs.retain_mut(|a| {
                    let raw = &src[a.span.start..a.span.end];
                    if let Some(prop) = raw.strip_prefix('{').and_then(|v| v.strip_suffix('}')) {
                        // {name} has a known prop name. A spread does not.
                        let prop = prop.trim();
                        if prop.starts_with("...") || prop.starts_with('@') {
                            return false;
                        }
                        a.name = prop.to_owned();
                        a.value = None;
                        a.value_span = None;
                    } else if let Some(s) = a.value_span {
                        let value = &src[s.start..s.end];
                        if value.contains('{') {
                            // Dynamic/interpolated props still match presence selectors.
                            let literal = value
                                .strip_prefix('{')
                                .and_then(|v| v.strip_suffix('}'))
                                .and_then(typescript::literal_string);
                            (a.value, a.value_span) =
                                literal.map(|(v, r)| (v, r.shift(s.start + 1))).unzip();
                        }
                    }
                    true
                });
                out.elements.push(el);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn block_and_attribute_calls() {
        let src = include_str!("../../../tests/svelte/Picker.svelte");
        let c = parse(src);
        assert!(c.errors.is_empty(), "{:?}", c.errors);
        let tags = &c.template.elements;
        assert_eq!(
            tags.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            ["input", "Label", "p", "Spinner", "p", "p"]
        );
        assert!(tags[1].attr("name").is_some());
        assert!(tags[1].attr("class:active").is_some());
        assert!(tags[1].attr("title").unwrap().value.is_none());
        let calls: Vec<_> = c
            .template
            .expressions
            .iter()
            .flat_map(|s| typescript::expression_calls(&src[s.start..s.end]))
            .map(|c| c.name)
            .collect();
        assert_eq!(
            calls,
            [
                "ready",
                "visible",
                "key",
                "selected",
                "legacy",
                "active",
                "display",
                "join",
                "loading",
                "fetchData",
                "format"
            ]
        );
        assert_eq!(c.script.imports[0].source, "legacy/ui");
        assert_eq!(c.script.calls[0].name, "$state");
        let s = c.styles.unwrap().px[0].span;
        assert_eq!(&src[s.start..s.end], "8px");
    }

    #[test]
    fn module_and_instance_scripts_preserve_offsets() {
        let src = r#"<script module lang="ts">export const title: string = label()</script>
<script>let ready = $state(false)</script>
<input bind:checked={ready} />
{#snippet row(x)}<p>{renderName(x)}</p>{/snippet}
{@render row(title)}"#;
        let c = parse(src);
        assert!(c.errors.is_empty(), "{:?}", c.errors);
        let text = |s: crate::Span| &src[s.start..s.end];
        assert_eq!(
            c.script
                .calls
                .iter()
                .map(|call| text(call.span))
                .collect::<Vec<_>>(),
            ["label()", "$state(false)"]
        );
        assert!(c.template.elements[0].attr("bind:checked").is_some());
        assert!(
            c.template
                .expressions
                .iter()
                .any(|s| text(*s).trim() == "renderName(x)")
        );
    }

    #[test]
    fn top_level_markup_and_literal_props() {
        let src = r#"<input type={'checkbox'} /><Input {...props} type={kind} />"#;
        let c = parse(src);
        assert!(c.errors.is_empty(), "{:?}", c.errors);
        let tags = &c.template.elements;
        assert_eq!(tags.len(), 2);
        let attr = tags[0].attr("type").unwrap();
        assert_eq!(attr.value.as_deref(), Some("checkbox"));
        let s = attr.value_span.unwrap();
        assert_eq!(&src[s.start..s.end], "checkbox");
        assert_eq!(tags[1].attrs.len(), 1);
        assert!(!tags[1].name_matches(&tags[1].name, "input"));
    }
}
