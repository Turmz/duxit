//! Svelte markup, including expressions embedded in block headers and props.
pub use crate::component::Component;
use crate::template::{Names, find, opening_tag, scan_name, span, string_end};
use crate::{Span, typescript};
use biome_html_syntax::{HtmlSyntaxKind as K, HtmlSyntaxNode};

pub fn parse(src: &str) -> Component {
    crate::component::parse(src, biome_languages::html::HtmlFileSource::svelte())
}

/// Rewrite valid Svelte that Biome rejects, without moving any byte:
/// a comment that opens an expression (`{/* why */ null}`), a non-null `!`
/// before a division (`{total! / 2}`), a type before the binding of a block
/// (`{#each rows as Row[] as row}`), a default in that binding
/// (`{#each rows as { open = true }}`) and a block without a binding
/// (`{#each { length: 3 }}`, `{#each rows, i (i)}`).
/// Also returns the expressions that this hides from the parser.
pub(crate) fn mask(src: &str) -> (String, Vec<Span>) {
    let b = src.as_bytes();
    let mut hidden = Vec::new();
    let mut out = b.to_vec();
    let space = |mut i: usize| {
        while b.get(i).is_some_and(u8::is_ascii_whitespace) {
            i += 1;
        }
        i
    };
    let mut depth = 0usize;
    // For each open block: is it an `{#each}` that became a `{#key}`?
    let mut blocks = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            // Text that is not markup: a mask that starts here could end outside.
            b'<' if b[i..].starts_with(b"<!--") => {
                i = find(b, i + 4, b"-->").map_or(b.len(), |e| e + 3);
                continue;
            }
            b'<' => {
                let end = scan_name(b, i + 1);
                if let name @ ("script" | "style") = &src[i + 1..end] {
                    i = find(b, end, format!("</{name}").as_bytes()).unwrap_or(b.len());
                    continue;
                }
            }
            b'{' if b[i..].starts_with(b"{#each")
                && b.get(i + 6).is_some_and(u8::is_ascii_whitespace) =>
            {
                depth += 1;
                let bare = mask_each(b, &mut out, i + "{#each ".len(), &mut hidden);
                if bare {
                    // The same shape, and the same expression.
                    out[i..i + 7].copy_from_slice(b"{#key  ");
                }
                blocks.push(bare);
            }
            b'{' if b[i..].starts_with(b"{/each}") => {
                if blocks.pop() == Some(true) {
                    out[i..i + 7].copy_from_slice(b"{/key} ");
                }
                i += 7;
                continue;
            }
            b'{' if b[i..].starts_with(b"{:else}") && blocks.last() == Some(&true) => {
                out[i..i + 7].fill(b' ');
                i += 7;
                continue;
            }
            b'{' => {
                match b.get(i + 1) {
                    Some(b'#') => blocks.push(false),
                    Some(b'/') if b.get(i + 2).is_some_and(u8::is_ascii_alphabetic) => {
                        blocks.pop();
                    }
                    _ => {}
                }
                depth += 1;
                let start = space(i + 1);
                if b[start..].starts_with(b"/*")
                    && let Some(end) = find(b, start + 2, b"*/")
                    // Svelte needs an expression after the comment.
                    && b.get(space(end + 2)) != Some(&b'}')
                {
                    blank(&mut out[start..end + 2], b'_');
                }
            }
            b'}' => depth = depth.saturating_sub(1),
            b'"' | b'\'' | b'`' | b'/' if depth > 0 => {
                i = literal_end(b, i).unwrap_or(i + 1);
                continue;
            }
            b'!' if i > 0
                && (b[i - 1].is_ascii_alphanumeric() || b"_$)]".contains(&b[i - 1]))
                && b.get(space(i + 1)) == Some(&b'/') =>
            {
                out[i] = b'_';
            }
            _ => {}
        }
        i += 1;
    }
    let text = String::from_utf8(out).expect("whole characters were replaced");
    (text, hidden)
}

fn blank(out: &mut [u8], with: u8) {
    for c in out {
        if !matches!(*c, b'\n' | b'\r') {
            *c = with;
        }
    }
}

/// Where the string, comment or regex that starts at `i` in an expression ends.
/// `None` for a division, or if it does not end.
fn literal_end(b: &[u8], i: usize) -> Option<usize> {
    if b[i] != b'/' {
        return string_end(b, i + 1, b[i]).map(|e| e + 1);
    }
    match b.get(i + 1)? {
        // `{/if}` ends a block.
        c if c.is_ascii_alphabetic() && i > 0 && b[i - 1] == b'{' => return None,
        b'*' => return find(b, i + 2, b"*/").map(|e| e + 2),
        b'/' => return find(b, i + 2, b"\n"),
        _ => {}
    }
    // After a value, `/` divides.
    let before = b[..i].iter().rfind(|c| !c.is_ascii_whitespace())?;
    if !b"([{,;:=!&|?+-*%<>~^".contains(before) {
        return None;
    }
    let mut class = false;
    let mut at = i + 1;
    loop {
        match b.get(at)? {
            b'\n' => return None,
            b'\\' => at += 1,
            b'[' => class = true,
            b']' => class = false,
            b'/' if !class => return Some(at + 1),
            _ => {}
        }
        at += 1;
    }
}

/// Mask the header of an `{#each}`. Only the last ` as ` names the binding:
/// those before it, and ` satisfies `, are TypeScript. True if the header is
/// only an expression.
fn mask_each(b: &[u8], out: &mut [u8], from: usize, hidden: &mut Vec<Span>) -> bool {
    let mut depth = 0usize;
    let mut found = Vec::new();
    let mut satisfies = None;
    let mut comma = None;
    // Where each bracket outside others closes.
    let mut closed = Vec::new();
    let mut i = from;
    while i < b.len() {
        match b[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b'}' if depth == 0 => break,
            // Broken: leave it, so the parser reports it.
            b')' | b']' if depth == 0 => return false,
            b')' | b']' | b'}' => {
                depth -= 1;
                if depth == 0 {
                    closed.push(i);
                }
            }
            b'"' | b'\'' | b'`' | b'/' => match literal_end(b, i) {
                Some(end) => {
                    // Biome counts brackets in strings too: `split('(')`.
                    for c in out[i..end].iter_mut().filter(|c| b"()[]{}".contains(c)) {
                        *c = b'_';
                    }
                    i = end;
                    continue;
                }
                None if b[i] == b'/' => {}
                None => return false,
            },
            _ if depth == 0 && word(b, i, b"as") => found.push(i),
            _ if depth == 0 && word(b, i, b"satisfies") => {
                satisfies = satisfies.or(Some(i));
            }
            b',' if depth == 0 => comma = Some(i),
            _ => {}
        }
        i += 1;
    }
    let header = b[from..i].trim_ascii();
    let last_word = header.rsplit(u8::is_ascii_whitespace).next();
    if i == b.len() || header.is_empty() || last_word == Some(b"as") {
        return false;
    }
    // Hide only valid code: an error in it must still be found.
    let valid = |before: &str, from: usize, to: usize, after: &str| {
        str::from_utf8(&b[from..to]).is_ok_and(|code| {
            let code = format!("{before}{code}{after}");
            typescript::module(&code).syntax_error.is_none()
        })
    };
    let Some(&last) = found.last() else {
        // Biome does not know a key here: `{#each rows, i (i)}`.
        if let Some(comma) = comma
            && let Some(key) = find(&b[..i], comma, b"(")
        {
            let end = b[..i].iter().rposition(|c| *c == b')').unwrap_or(key);
            if key < end && valid("", key, i, ";") {
                hidden.push(Span::new(key + 1, end));
                blank(&mut out[key..i], b' ');
            }
        }
        return comma.is_none();
    };
    let types = found[0].min(satisfies.unwrap_or(last));
    let ty = b.get(types + 1..last).unwrap_or_default();
    // More than the word itself.
    if ty.trim_ascii().iter().any(u8::is_ascii_whitespace) && valid("(", from, last, ");") {
        blank(&mut out[types..last], b'_');
    }
    let binding = last + " as".len();
    let binding = binding
        + b[binding..]
            .iter()
            .take_while(|c| c.is_ascii_whitespace())
            .count();
    if matches!(b[binding], b'{' | b'[')
        && let Some(&end) = closed.iter().find(|c| **c > binding)
        && b[binding..end].contains(&b'=')
        && valid("let ", binding, end + 1, " = 0;")
    {
        defaults(b, binding, end, hidden);
        blank(&mut out[binding..=end], b'_');
    }
    false
}

/// Is there whitespace at `i`, then `word`, then whitespace?
fn word(b: &[u8], i: usize, word: &[u8]) -> bool {
    b[i].is_ascii_whitespace()
        && b[i + 1..].starts_with(word)
        && b.get(i + 1 + word.len())
            .is_some_and(u8::is_ascii_whitespace)
}

/// The default values in a binding: `f()` in `{ open = f() }`.
fn defaults(b: &[u8], from: usize, to: usize, out: &mut Vec<Span>) {
    let mut depth = 0usize;
    // Where the current default starts, and how deep.
    let mut value = None;
    let mut i = from;
    while i <= to {
        match b[i] {
            b'"' | b'\'' | b'`' | b'/' => {
                i = literal_end(b, i).unwrap_or(i + 1);
                continue;
            }
            b'=' if value.is_none() => value = Some((i + 1, depth)),
            b'(' | b'[' | b'{' => depth += 1,
            b',' | b')' | b']' | b'}' => {
                if let Some((start, _)) = value.filter(|v| v.1 == depth) {
                    out.push(Span::new(start, i));
                    value = None;
                }
                if b[i] != b',' {
                    depth = depth.saturating_sub(1);
                }
            }
            _ => {}
        }
        i += 1;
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
{#each tabs satisfies Tab[] as tab, i}<q>{tab}</q>{/each}
{#each tabs as Tab[] satisfies Tab[] as { open = true, at: [x = g(1, 2)] = [h()], w = () => k(1) }, i (x)}<q></q>{/each}
{#each tabs as  { open = o(1) }}{/each}{#each tabs as
  { open = o(2) }}{/each}{#each
  tabs as Tab[]
  as [open = o(3)], i (open)}{/each}
{#each { length: count() }}{#if x}<a></a>{:else}<a></a>{/if}{:else}<em></em>{/each}
{#each { length: 3 }, i (key(i, "("))}{#each Array(2)}<em></em>{/each}{/each}
<style>:global(.dark) .a { padding: 8px; }</style>"#;
        let c = parse(src);
        assert!(c.errors.is_empty(), "{:?}", c.errors);
        let names: Vec<_> = c.template.elements.iter().map(|e| &e.name[..]).collect();
        assert_eq!(
            names,
            ["media", "b", "i", "u", "s", "q", "q", "a", "a", "em", "em"]
        );
        let spans = c.template.expressions.iter();
        let texts: Vec<_> = spans.map(|s| &src[s.start..s.end]).collect();
        for text in [
            "load() as { id: string }[]",
            "split('x as y')",
            "name(row)",
            "{ length: count() }",
            "Array(2)",
            // Hidden from the parser by a mask.
            "key(i, \"(\")",
            "g(1, 2)",
            "o(1)",
            "o(2)",
            "o(3)",
            "[h()]",
            "() => k(1)",
        ] {
            assert!(texts.iter().any(|t| t.trim() == text), "{text}: {texts:?}");
        }
        // Broken markup is still an error.
        for bad in [
            "{#each rows as}<b></b>{/each}",
            "{#each rows as as row}<b></b>{/each}",
            "{#each rows as !!! ] as row}<b></b>{/each}",
            "{/* only a comment */}",
            "{#each }<b></b>{/each}",
            "{#each rows as { ...rest, open = true }}<b />{/each}",
            "{#each rows as { open = }}<b />{/each}",
            "{#each rows, i (a b)}<b />{/each}",
            "{#each rows as Row[[] as row}<b />{/each}",
            "{#each rows}<b></b>",
            "{#each rows}<b></b>{/if}",
            "<p>a < b</p>",
            "<p>{/if}</p>",
        ] {
            assert!(!parse(bad).errors.is_empty(), "{bad}");
        }
    }

    #[test]
    fn masking_ignores_comments_scripts_and_styles() {
        for src in [
            "<!-- The {#each block lists rows. -->\n<p>known as A</p>\n<b></b>\n<p>sold as B</p>",
            "<script>\n// The {#each block\n</script>\n<p>known as A</p>\n<b></b>\n<p>sold as B</p>",
            "<script>const route = '/files{/*path}';</script>\n<b>{route}</b>\n<style>/* x */ b { color: red; }</style>",
            "<!-- {/* old -->\n<b></b>\n<!-- */} -->",
            "{#each s.split('(') as string[] as x}<b>{x}</b>{/each}",
            "{#each text.split(/[\"]/) as part}<i>{part}</i>{/each}\n<b class=\"x\">{y}</b>",
            "{#each text.split(/[\"(]/) as string[] as part}<i>{part}</i>{/each}\n<b class=\"x\">{y}</b>",
            "{#each /* don't */ rows as Row[] as x}<i>{x}</i>{/each}\n<b>it's</b>",
            "<Route path={'/files{/*path}'} />\n{total! / 2}<b></b>\n<style>\n/* colors */\nb { color: red; }\n</style>",
            "<p>{'{/* '}</p><b></b>{total! / 2}<p>{'*/ x'}</p>",
            "{#if a}<i></i>{/if}{total! / 2}<b></b>{#if c}<i></i>{/if}<p>{d! / 2}</p>",
            "<p>{\"{#each \"}</p>{total! / 2}<b></b><p>x as y as z}</p>",
        ] {
            let c = parse(src);
            assert!(c.errors.is_empty(), "{src}: {:?}", c.errors);
            assert!(c.template.elements.iter().any(|e| e.name == "b"), "{src}");
        }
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
