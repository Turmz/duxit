//! Vue-specific template directives and expressions.
pub use crate::component::Component;
use crate::template::{Template, find, is_text, opening_tag, scan_name, span, tag_end};
use crate::typescript;
use biome_html_syntax::{HtmlSyntaxKind as K, HtmlSyntaxNode};

pub fn parse(src: &str) -> Component {
    crate::component::parse(src, biome_languages::html::HtmlFileSource::vue())
}

/// Rewrite valid Vue that Biome rejects, without moving any byte:
/// `v-for="item, i of list"` (Biome needs parentheses) and attribute names
/// with a dot, as UnoCSS uses (`<div gap-0.5>`), and a closing tag in another
/// case than its opening tag (`<Transition></transition>`), and a `<` in text.
pub(crate) fn mask(src: &str) -> String {
    let b = src.as_bytes();
    let mut out = b.to_vec();
    let mut open: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i..].starts_with(b"<!--") {
            i = find(b, i + 4, b"-->").map_or(b.len(), |e| e + 3);
        } else if b[i] == b'<' && b.get(i + 1).is_some_and(u8::is_ascii_alphabetic) {
            let name_end = scan_name(b, i + 1);
            let name = &src[i + 1..name_end];
            let end = tag_end(b, name_end);
            mask_attrs(b, &mut out, name_end, end);
            i = end;
            if src[..end].ends_with("/>") {
                continue;
            }
            open.push(name);
            if matches!(name, "script" | "style") {
                i = find(b, i, format!("</{name}").as_bytes()).unwrap_or(b.len());
            }
        } else if b[i..].starts_with(b"</") {
            let end = scan_name(b, i + 2);
            let name = &src[i + 2..end];
            // Another tag can differ only in case: `<Input><input></Input>`.
            let same = open.iter().rposition(|o| *o == name);
            let same = same.or_else(|| open.iter().rposition(|o| o.eq_ignore_ascii_case(name)));
            if let Some(at) = same {
                out[i + 2..end].copy_from_slice(open[at].as_bytes());
                open.truncate(at);
            }
            i = end;
        } else {
            if is_text(b, i) {
                out[i] = b'_';
            }
            i += 1;
        }
    }
    // Whole characters were replaced.
    String::from_utf8(out).expect("masking keeps UTF-8")
}

fn mask_attrs(b: &[u8], out: &mut [u8], from: usize, to: usize) {
    let mut i = from;
    while i < to {
        if b[i].is_ascii_whitespace() || matches!(b[i], b'/' | b'>') {
            i += 1;
            continue;
        }
        let start = i;
        while i < to && !b[i].is_ascii_whitespace() && !matches!(b[i], b'=' | b'/' | b'>') {
            i += 1;
        }
        let name = &b[start..i];
        // In a directive a dot starts a modifier or a prop: `@click.stop`, `.prop`.
        if !name.starts_with(b"v-") && !name.starts_with(b".") && !b":@#".contains(&b[start]) {
            for c in out[start..i].iter_mut().filter(|c| **c == b'.') {
                *c = b'_';
            }
        }
        while i < to && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if b.get(i) != Some(&b'=') {
            continue;
        }
        i += 1;
        while i < to && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let Some(q @ (b'"' | b'\'')) = b.get(i).copied() else {
            while i < to && !b[i].is_ascii_whitespace() && b[i] != b'>' {
                i += 1;
            }
            continue;
        };
        let end = find(b, i + 1, &[q]).unwrap_or(to);
        if name == b"v-for" {
            mask_v_for(&b[i + 1..end], &mut out[i + 1..end]);
        }
        i = end + 1;
    }
}

/// `item, i of list` becomes `item__i of list`: one plain name.
fn mask_v_for(value: &[u8], out: &mut [u8]) {
    let from = value.iter().take_while(|c| c.is_ascii_whitespace()).count();
    let end = [&b" of "[..], b" in "]
        .iter()
        .filter_map(|word| find(value, from, word))
        .min();
    let Some(end) = end else { return };
    let plain = |c: &u8| *c >= 0x80 || c.is_ascii_alphanumeric() || b"_$".contains(c);
    let mut names = value[from..end]
        .split(|c| *c == b',')
        .map(<[u8]>::trim_ascii);
    if value[from..end].contains(&b',') && names.all(|n| !n.is_empty() && n.iter().all(plain)) {
        for c in &mut out[from..end] {
            if !plain(c) || *c >= 0x80 {
                *c = b'_';
            }
        }
    }
}

pub(crate) fn collect_template(body: &HtmlSyntaxNode, src: &str, template: &mut Template) {
    let mut raw_until = 0;
    for node in body.descendants() {
        if usize::from(node.text_trimmed_range().start()) < raw_until {
            continue;
        }
        match node.kind() {
            // Interpolations and the right-hand expression of v-for.
            K::HTML_TEXT_EXPRESSION => template.expressions.push(span(node.text_trimmed_range())),
            K::HTML_OPENING_ELEMENT | K::HTML_SELF_CLOSING_ELEMENT => {
                let Some(mut el) = opening_tag(&node, src) else {
                    continue;
                };
                el.names = crate::template::Names::Vue;
                if el.attr("v-pre").is_some() {
                    let root = if node.kind() == K::HTML_OPENING_ELEMENT {
                        node.parent().unwrap_or(node)
                    } else {
                        node
                    };
                    raw_until = span(root.text_trimmed_range()).end;
                    template.elements.push(el);
                    continue;
                }
                for a in &el.attrs {
                    if let Some((prefix, arg)) = a.name.split_once('[')
                        && (prefix.starts_with([':', '@', '#']) || prefix.starts_with("v-"))
                        && let Some(end) = arg.rfind(']')
                    {
                        let start = a.span.start + prefix.len() + 1;
                        template
                            .expressions
                            .push(crate::Span::new(start, start + end));
                    }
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

/// Vue allows a hyphenated component or prop spelling in place of camel case.
/// Do not conflate single-word components such as Input with native input.
pub(crate) fn equivalent(a: &str, b: &str) -> bool {
    fn kebab(s: &str) -> String {
        let mut out = String::new();
        for (i, c) in s.char_indices() {
            if i > 0 && c.is_ascii_uppercase() && !out.ends_with([':', '-']) {
                out.push('-');
            }
            out.push(c.to_ascii_lowercase());
        }
        out
    }
    (a.contains('-') || b.contains('-')) && kebab(a) == kebab(b)
}

fn entity(raw: &str) -> Option<String> {
    if let Some(number) = raw.strip_prefix("&#") {
        let number = number.strip_suffix(';')?;
        let code = if let Some(hex) = number.strip_prefix(['x', 'X']) {
            u32::from_str_radix(hex, 16).ok()?
        } else {
            number.parse().ok()?
        };
        return char::from_u32(code).map(|c| c.to_string());
    }
    swc_html_utils::HTML_ENTITIES
        .get(raw)
        .map(|e| e.characters.clone())
}

/// Decode character references and map decoded byte boundaries back to source.
pub fn expression_calls(raw: &str) -> Vec<typescript::Call> {
    if !raw.contains('&') {
        return typescript::expression_calls(raw);
    }
    let mut decoded = String::new();
    let mut offsets = Vec::new();
    let mut pos = 0;
    while pos < raw.len() {
        let rest = &raw[pos..];
        if rest.starts_with('&')
            && let Some(end) = rest.bytes().take(40).position(|b| b == b';')
            && let Some(value) = entity(&rest[..=end])
        {
            offsets.extend(std::iter::repeat_n(pos, value.len()));
            decoded.push_str(&value);
            pos += end + 1;
        } else {
            let c = rest.chars().next().unwrap();
            offsets.extend(pos..pos + c.len_utf8());
            decoded.push(c);
            pos += c.len_utf8();
        }
    }
    offsets.push(raw.len());
    let mut calls = typescript::expression_calls(&decoded);
    for c in &mut calls {
        c.span = crate::Span::new(offsets[c.span.start], offsets[c.span.end]);
    }
    calls
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Span;
    #[test]
    fn pre_and_entities_preserve_original_ranges() {
        let c = parse(include_str!("../../../tests/vue/Bindings.vue"));
        assert!(c.errors.is_empty(), "{:?}", c.errors);
        assert!(c.template.elements.iter().all(|e| e.name != "span"));
        assert!(equivalent("MyButton", "my-button"));
        assert!(equivalent(":model-value", ":modelValue"));
        let raw = "ok &amp;&amp; names.join(&#x22;, &#34;)";
        let calls = expression_calls(raw);
        let s = calls[0].span;
        assert_eq!(&raw[s.start..s.end], "names.join(&#x22;, &#34;)");
        assert_eq!(calls[0].args[0].as_deref(), Some(", "));
    }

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
    fn accepts_unocss_v_for_and_deep() {
        let src = r#"<template><div gap-0.5 mx-1.25rem :title="a.b" @click.stop="go()">
<b v-for="é, i of list.map(f)" :key="i" /><i v-for="(x, i) in xs" />
<Transition><Input /></transition> Safari < 18</div></template>
<style>.a :deep(> *), :slotted(p) { margin: 8px; }</style>"#;
        let c = parse(src);
        assert!(c.errors.is_empty(), "{:?}", c.errors);
        let tags = &c.template.elements;
        let names: Vec<_> = tags.iter().map(|e| &e.name[..]).collect();
        assert_eq!(names, ["div", "b", "i", "Transition", "Input"]);
        assert!(tags[0].attr("gap-0.5").is_some());
        assert!(tags[0].attr("@click.stop").is_some());
        let mut texts = c.template.expressions.iter().map(|s| &src[s.start..s.end]);
        assert!(texts.any(|t| t.trim() == "list.map(f)"));
        assert_eq!(c.styles.unwrap().px.len(), 1);
        // Broken markup is still an error.
        let bad = [
            "<b v-for=\"x y, i of list\" />",
            "<b v-for=\"x, i\" />",
            "<b></i>",
            "<b",
        ];
        for body in bad {
            let src = format!("<template><div>{body}</div></template>");
            assert!(!parse(&src).errors.is_empty(), "{body}");
        }
    }

    #[test]
    fn closing_tags_match_the_exact_name_first() {
        for body in [
            "<Input><input type='text'></Input>",
            "<Link><link></Link>",
            "<p>{{ '<P>' }}</p>",
            "<b v-for='item,\n i of list' />",
        ] {
            let c = parse(&format!("<template>{body}</template>"));
            assert!(c.errors.is_empty(), "{body}: {:?}", c.errors);
        }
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
