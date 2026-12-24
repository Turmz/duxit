//! Svelte markup, including expressions embedded in block headers and props.
pub use crate::component::Component;
use crate::template::{Names, find, opening_tag, span};
use crate::typescript;
use biome_html_syntax::{HtmlSyntaxKind as K, HtmlSyntaxNode};

pub fn parse(src: &str) -> Component {
    crate::component::parse(src, biome_languages::html::HtmlFileSource::svelte())
}

/// Rewrite valid Svelte that Biome rejects, without moving any byte:
/// a comment that opens an expression (`{/* why */ null}`), a non-null `!`
/// before a division (`{total! / 2}`) and a type before the binding of a block
/// (`{#each rows as Row[] as row}`).
pub(crate) fn mask(src: &str) -> String {
    let b = src.as_bytes();
    let mut out = b.to_vec();
    let space = |mut i: usize| {
        while b.get(i).is_some_and(u8::is_ascii_whitespace) {
            i += 1;
        }
        i
    };
    for i in 0..b.len() {
        match b[i] {
            b'{' if b[i..].starts_with(b"{#each ") => mask_type(b, &mut out, i + 1),
            b'{' => {
                let start = space(i + 1);
                if b[start..].starts_with(b"/*")
                    && let Some(end) = find(b, start + 2, b"*/")
                {
                    for c in &mut out[start..end + 2] {
                        if !matches!(*c, b'\n' | b'\r') {
                            *c = b'_';
                        }
                    }
                }
            }
            b'!' if i > 0
                && (b[i - 1].is_ascii_alphanumeric() || b"_$)]".contains(&b[i - 1]))
                && b.get(space(i + 1)) == Some(&b'/') =>
            {
                out[i] = b'_';
            }
            _ => {}
        }
    }
    String::from_utf8(out).expect("whole characters were replaced")
}

/// Only the last ` as ` of an `{#each}` header names the binding. Those before
/// it are TypeScript.
fn mask_type(b: &[u8], out: &mut [u8], from: usize) {
    let mut depth = 0usize;
    let mut found = Vec::new();
    for i in from..b.len() {
        match b[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b'}' if depth == 0 => break,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            b' ' if depth == 0 && b[i..].starts_with(b" as ") => found.push(i),
            _ => {}
        }
    }
    if let [first, .., last] = found[..] {
        for c in &mut out[first..last] {
            if !matches!(*c, b'\n' | b'\r') {
                *c = b'_';
            }
        }
    }
}

pub(crate) fn collect_template(block: &HtmlSyntaxNode, src: &str, component: &mut Component) {
    let out = &mut component.template;
    for node in block.descendants() {
        match node.kind() {
            // Biome separates each/await expressions from their bindings.
            K::HTML_TEXT_EXPRESSION => {
                let mut s = span(node.text_trimmed_range());
                let text = &src[s.start..s.end];
                if node
                    .parent()
                    .is_some_and(|p| p.kind() == K::SVELTE_SNIPPET_OPENING_BLOCK)
                {
                    // The signature declares a function. Parse it as one so only
                    // calls in parameter initializers count, including nested calls.
                    const PREFIX: &str = "function ";
                    let declaration = format!("{PREFIX}{text} {{}}");
                    for mut call in typescript::module(&declaration).calls {
                        if call.span.start >= PREFIX.len()
                            && call.span.end <= PREFIX.len() + text.len()
                        {
                            call.span.start = s.start + (call.span.start - PREFIX.len());
                            call.span.end = s.start + (call.span.end - PREFIX.len());
                            component.script.calls.push(call);
                        }
                    }
                    continue;
                }
                if let Some(spread) = text.trim_start().strip_prefix("...") {
                    s.start = s.end - spread.len();
                }
                out.expressions.push(s);
            }
            K::HTML_OPENING_ELEMENT | K::HTML_SELF_CLOSING_ELEMENT => {
                let Some(mut el) = opening_tag(&node, src) else {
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
{#snippet row(x = fallback())}<p>{renderName(x)}</p>{/snippet}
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
            ["label()", "$state(false)", "fallback()"]
        );
        assert!(c.template.elements[0].attr("bind:checked").is_some());
        let calls: Vec<_> = c
            .template
            .expressions
            .iter()
            .flat_map(|s| {
                typescript::expression_calls(text(*s))
                    .into_iter()
                    .map(|call| text(call.span.shift(s.start)))
            })
            .collect();
        assert_eq!(calls, ["renderName(x)", "row(title)"]);
    }

    #[test]
    fn accepts_typescript_and_comments_in_markup() {
        let src = r#"{/* why: https://example.com */ null}
<media title={total! / 2} />
{#each rows as Row[] as row (row.id)}<b>{name(row)}</b>{/each}
{#each load() as { id: string }[] as { id }, i}<i>{id}</i>{/each}
{#each ['é', 'b'] as const as x}<u>{x}</u>{/each}
{#each split('x as y') as z}<s>{z}</s>{/each}
<style>:global(.dark) .a { padding: 8px; }</style>"#;
        let c = parse(src);
        assert!(c.errors.is_empty(), "{:?}", c.errors);
        let names: Vec<_> = c.template.elements.iter().map(|e| &e.name[..]).collect();
        assert_eq!(names, ["media", "b", "i", "u", "s"]);
        let spans = c.template.expressions.iter();
        let texts: Vec<_> = spans.map(|s| &src[s.start..s.end]).collect();
        for text in ["load() as { id: string }[]", "split('x as y')", "name(row)"] {
            assert!(texts.iter().any(|t| t.trim() == text), "{text}: {texts:?}");
        }
        // Broken markup is still an error.
        assert!(!parse("{#each rows as}<b></b>{/each}").errors.is_empty());
        assert!(!parse("<p>{/if}</p>").errors.is_empty());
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
