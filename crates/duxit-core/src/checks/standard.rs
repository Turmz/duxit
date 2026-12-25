//! Checks for static markup and stylesheet facts shared by the framework parsers.

use super::{FileCtx, Hit};
use duxit_parsers::template::{Attr, Element, Names, Template};
use std::collections::{HashMap, HashSet};

pub(super) fn run(name: &str, file: &FileCtx) -> Vec<Hit> {
    if name == "no-nested-light-dark" {
        return file
            .sheet
            .into_iter()
            .flat_map(|s| &s.nested_light_dark)
            .map(|span| {
                Hit::new(
                    span.start,
                    span.end,
                    "Use a single light-dark() pair instead of nesting color choices".into(),
                )
            })
            .collect();
    }
    let mut hits = Vec::new();
    if name == "min-input-font-size"
        && let Some(sheet) = file.sheet
    {
        for span in &sheet.field_font_sizes {
            let size = &file.src[span.start..span.end];
            if small_size(size) {
                let mut hit = Hit::new(span.start, span.end, field_message(size));
                if sheet.sets_root_font_size {
                    hit.message
                        .push_str(". Check the computed size against the custom root font size");
                } else {
                    hit.message.push_str(". Preview assumes a 16px root");
                    hit.edit = Some(super::Edit::Review("1rem".into()));
                }
                hits.push(hit);
            }
        }
    }
    for parsed in file.templates {
        let src = parsed.inline.as_ref().map_or(file.src, |t| t.text());
        let near = (name == "click-needs-button").then(|| near_controls(&parsed.template));
        for el in &parsed.template.elements {
            // A component may use similarly named props for unrelated purposes.
            if el.names != Names::Html
                && (el.name.starts_with(char::is_uppercase) || el.name.contains('.'))
            {
                continue;
            }
            let mut report = |a: &Attr, message: String| {
                hits.push(Hit::new(
                    parsed.pos(a.span.start),
                    parsed.pos(a.span.end),
                    message,
                ))
            };
            match name {
                "min-input-font-size" => {
                    if let Some((attr, size)) = small_field(el) {
                        report(attr, field_message(&size));
                    }
                }
                "no-positive-tabindex" => {
                    if let Some((a, n)) = tab_index(el)
                        && n > 0
                    {
                        report(
                            a,
                            "Keep keyboard focus in document order. Use tabindex=0 or -1".into(),
                        );
                    }
                }
                "no-hidden-tabstop" => {
                    if let Some(a) = el.attr("aria-hidden")
                        && value(a).is_some_and(|s| s.eq_ignore_ascii_case("true"))
                        && tab_stop(el)
                    {
                        report(a, "Remove aria-hidden from this keyboard tab stop".into());
                    }
                }
                "no-zoom-lock" => {
                    if el.name_matches(&el.name, "meta")
                        && el
                            .attr("name")
                            .and_then(value)
                            .is_some_and(|s| s.eq_ignore_ascii_case("viewport"))
                        && let Some(a) = el.attr("content")
                        && value(a).is_some_and(locks_zoom)
                    {
                        report(
                            a,
                            "Allow at least 200% zoom in the viewport settings".into(),
                        );
                    }
                }
                "no-javascript-url" => {
                    if ["a", "area"]
                        .iter()
                        .any(|tag| el.name_matches(&el.name, tag))
                        && let Some(a) = el.attr("href")
                        && let Some((scheme, _)) = value(a).and_then(|v| v.split_once(':'))
                        && scheme.eq_ignore_ascii_case("javascript")
                    {
                        report(
                            a,
                            "Use a real link destination or a button for an action".into(),
                        );
                    }
                }
                "img-alt" => {
                    if el.name_matches(&el.name, "img")
                        && !NAMED.iter().chain(&["alt", "role"]).any(|n| sets(el, n))
                        && !spreads(el, src)
                    {
                        hits.push(on_tag(
                            parsed.pos(el.span.start),
                            el,
                            "Add `alt` text, or `alt=\"\"` if the image is decoration",
                        ));
                    }
                }
                "icon-button-name" => {
                    if el.name_matches(&el.name, "button")
                        && !NAMED.iter().any(|n| sets(el, n))
                        && !spreads(el, src)
                        && only_icons(el, &parsed.template, src)
                    {
                        hits.push(on_tag(
                            parsed.pos(el.span.start),
                            el,
                            "Add an `aria-label`: this button has only an icon",
                        ));
                    }
                }
                "click-needs-button" => {
                    if let Some(a) = static_click(el, src)
                        && !spreads(el, src)
                        && !near.as_ref().is_some_and(|n| n.contains(&el.span.start))
                    {
                        report(
                            a,
                            format!(
                                "Use a `<button>`: a keyboard cannot reach this `<{}>`",
                                el.name
                            ),
                        );
                    }
                }
                "i18n-attribute-exists" => {
                    for marker in &el.attrs {
                        if let Some(target) = marker.name.strip_prefix("i18n-")
                            && !target.is_empty()
                            && el.attr(target).is_none()
                            && el.attr(&format!("[{target}]")).is_none()
                            && el.attr(&format!("[attr.{target}]")).is_none()
                        {
                            report(
                                marker,
                                format!(
                                    "Add the missing `{target}` attribute or remove `{}`",
                                    marker.name
                                ),
                            );
                        }
                    }
                }
                _ => {}
            }
        }
    }
    hits
}

/// Attributes that name an element, take it out of the accessibility tree
/// or fill it at run time.
const NAMED: &[&str] = &[
    "aria-label",
    "aria-labelledby",
    "title",
    "aria-hidden",
    "hidden",
    "innerhtml",
    "textcontent",
    "v-html",
    "v-text",
    "dangerouslysetinnerhtml",
];

/// A problem on the tag name, so that a long tag is not marked whole.
fn on_tag(start: usize, el: &Element, message: &str) -> Hit {
    Hit::new(start, start + 1 + el.name.len(), message.into())
}

/// The attribute of `el`, written or bound (`:alt`, `[attr.alt]`).
pub(super) fn bound<'a>(el: &'a Element, name: &str) -> Option<&'a Attr> {
    el.attrs.iter().find(|a| {
        let n = a.name.trim_start_matches('[').trim_end_matches(']');
        let n = ["attr.", "v-bind:", "bind:", ":"]
            .iter()
            .find_map(|p| n.strip_prefix(p))
            .unwrap_or(n);
        let is_bound = n.len() < a.name.len();
        let n = n.split('.').next().unwrap_or(n);
        n.eq_ignore_ascii_case(name)
            // The DOM property works in a binding, not as an attribute.
            || (is_bound && name == "aria-label" && n == "ariaLabel")
    })
}

fn sets(el: &Element, name: &str) -> bool {
    bound(el, name).is_some()
}

/// The value as written, also if it is an expression, without its quotes.
pub(super) fn written<'a>(a: &Attr, src: &'a str) -> &'a str {
    let raw = &src[a.span.start..a.span.end];
    let value = raw.split_once('=').map_or("", |(_, v)| v.trim());
    unwrap(value, '"', '"')
        .or_else(|| unwrap(value, '\'', '\''))
        .unwrap_or(value)
}

/// The text between `open` and `close`.
fn unwrap(s: &str, open: char, close: char) -> Option<&str> {
    s.strip_prefix(open)?.strip_suffix(close).map(str::trim)
}

/// `{...props}` or `v-bind="props"`: the tag can have any attribute.
fn spreads(el: &Element, src: &str) -> bool {
    let start = el.span.start;
    let in_value = |at: usize| {
        el.attrs
            .iter()
            .any(|a| a.span.start < at && at < a.span.end)
    };
    el.attr("v-bind").is_some()
        || src[start..el.span.end].match_indices("...").any(|(i, _)| {
            let at = start + i;
            src[start..at].trim_end().ends_with('{') && !in_value(at)
        })
}

/// The words of a name such as `dialog-mask`, `styles.dialogMask` or `XIcon`.
fn words(name: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    for c in name.chars() {
        if c.is_uppercase() || !c.is_alphanumeric() {
            out.push(String::new());
        }
        if c.is_alphanumeric() {
            out.last_mut().unwrap().extend(c.to_lowercase());
        }
    }
    out.retain(|w| !w.is_empty());
    out
}

fn is_icon(name: &str) -> bool {
    let words = words(name);
    let icon = |w: Option<&String>| w.is_some_and(|w| w == "icon" || w == "icons");
    matches!(name, "svg" | "i")
        || (icon(words.first()) || icon(words.last()))
            && !words.iter().any(|w| w == "text" || w == "label")
}

/// The end of the content that starts at `at`, and the end of its closing tag.
fn closing(name: &str, at: usize, template: &Template, src: &str) -> Option<(usize, usize)> {
    let mut depth = 0;
    for (i, _) in src[at..].match_indices(name) {
        let start = at + i;
        let after = start + name.len();
        if !src[after..].starts_with(|c: char| c == '>' || c == '/' || c.is_whitespace()) {
            continue;
        }
        if src[..start].ends_with("</") {
            if depth == 0 {
                return Some((start - 2, after + src[after..].find('>')? + 1));
            }
            depth -= 1;
        } else if src[..start].ends_with('<')
            && let Ok(i) = template
                .elements
                .binary_search_by_key(&(start - 1), |e| e.span.start)
            && !src[..template.elements[i].span.end].ends_with("/>")
        {
            depth += 1;
        }
    }
    None
}

/// Is an icon the only content of the button? Any text, expression or other
/// element can hold a name, so those count as one.
fn only_icons(outer: &Element, template: &Template, src: &str) -> bool {
    if src[..outer.span.end].ends_with("/>") {
        return false;
    }
    let mut icons = false;
    let mut at = outer.span.end;
    loop {
        at += src[at..].len() - src[at..].trim_start().len();
        let rest = &src[at..];
        if rest.starts_with("</") {
            return icons;
        }
        if rest.starts_with("<!--") {
            let Some(end) = rest.find("-->") else {
                return false;
            };
            at += end + 3;
            continue;
        }
        let elements = &template.elements;
        let Ok(i) = elements.binary_search_by_key(&at, |e| e.span.start) else {
            return false;
        };
        let el = &elements[i];
        if !is_icon(&el.name)
            || [
                "aria-label",
                "aria-labelledby",
                "title",
                "alt",
                "label",
                "text",
                "children",
            ]
            .iter()
            .any(|n| sets(el, n))
        {
            return false;
        }
        icons = true;
        at = el.span.end;
        if !src[..at].ends_with("/>") {
            let Some((end, next)) = closing(&el.name, at, template, src) else {
                return false;
            };
            let content = src[at..end].trim();
            let has_name = if el.name == "svg" {
                content.contains("<title") || content.contains("<text")
            } else if content.contains('<') {
                !only_icons(el, template, src)
            } else if el.name == "i" {
                // `<i class="material-icons">close</i>` draws an icon.
                !content.is_empty()
                    && !el
                        .attr("class")
                        .is_some_and(|a| written(a, src).contains("material"))
            } else {
                // Plain text and `{{ name }}` select the icon of an icon font.
                content.contains('{') && !content.contains("{{")
            };
            if has_name {
                return false;
            }
            at = next;
        }
    }
}

/// Does the handler only stop the event, as `@click.stop` does?
fn only_stops(handler: &str) -> bool {
    let body = unwrap(handler, '{', '}').unwrap_or(handler);
    let body = body.split_once("=>").map_or(body, |(_, b)| b.trim());
    unwrap(body, '{', '}')
        .unwrap_or(body)
        .split([';', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .all(|s| {
            s.strip_suffix("()")
                .and_then(|s| s.rsplit_once('.'))
                .is_some_and(|(event, method)| {
                    matches!(
                        method,
                        "stopPropagation" | "stopImmediatePropagation" | "preventDefault"
                    ) && event
                        .chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, '_' | '$' | '.' | '?'))
                })
        })
}

/// The click handler of an element that a keyboard cannot reach.
fn static_click<'a>(el: &'a Element, src: &str) -> Option<&'a Attr> {
    if !["div", "span", "li", "td", "tr", "p", "img", "svg", "i"]
        .iter()
        .any(|tag| el.name_matches(&el.name, tag))
    {
        return None;
    }
    let reachable = ["role", "tabindex", "aria-hidden", "contenteditable"]
        .iter()
        .any(|n| sets(el, n))
        || el.attrs.iter().any(|a| {
            let n = a.name.to_ascii_lowercase();
            ["keydown", "keyup", "keypress"]
                .iter()
                .any(|k| n.contains(k))
        });
    // A click on a backdrop closes what it is behind. Escape does the same.
    let backdrop = el.attrs.iter().any(|a| {
        matches!(
            a.name.as_str(),
            "class" | "className" | ":class" | "v-bind:class" | "[class]" | "[ngClass]"
        ) && written(a, src)
            .split(|c: char| c.is_whitespace() || "'\"`{}(),".contains(c))
            // Not `hover:bg-overlay` or `[mask-image:none]`.
            .filter(|c| !c.contains([':', '[']))
            .any(|c| {
                words(c).last().is_some_and(|w| {
                    matches!(w.as_str(), "backdrop" | "overlay" | "scrim" | "mask")
                })
            })
    });
    if reachable || backdrop {
        return None;
    }
    el.attrs.iter().find(|a| {
        let n = a.name.to_ascii_lowercase();
        let (event, modifiers) = n.split_at(n.find(['.', '|']).unwrap_or(n.len()));
        matches!(
            event,
            "(click)" | "@click" | "v-on:click" | "on:click" | "onclick"
        ) && !["self", "middle", "right"].iter().any(|m| modifiers.contains(m))
            // Without a value it only stops or forwards the event.
            && match src[a.span.start..a.span.end].contains('=') {
                true => !only_stops(written(a, src)),
                false => src[a.span.start..].starts_with('{'),
            }
    })
}

/// The start of each element that is in a control, or has a control in it
/// that can do the same.
fn near_controls(template: &Template) -> HashSet<usize> {
    let control = |e: &Element| {
        [
            "a", "button", "label", "input", "select", "textarea", "summary",
        ]
        .iter()
        .any(|tag| e.name_matches(&e.name, tag))
            || {
                // Components: `VCheckbox`, `router-link`, `IconButton`.
                let name = e.name.to_ascii_lowercase();
                name.contains("button")
                    || ["link", "checkbox", "radio", "switch", "input", "select"]
                        .iter()
                        .any(|w| name.ends_with(w))
            }
    };
    let mut parents = HashMap::new();
    let mut inside = HashSet::new();
    let mut around = HashSet::new();
    // In source order, so a parent comes before its children.
    for el in &template.elements {
        parents.insert(el.span.start, el.parent_start);
        let is_control = control(el);
        if is_control || el.parent_start.is_some_and(|p| inside.contains(&p)) {
            inside.insert(el.span.start);
        }
        let mut up = el.parent_start.filter(|_| is_control);
        while let Some(start) = up {
            if !around.insert(start) {
                break;
            }
            up = parents.get(&start).copied().flatten();
        }
    }
    inside.extend(around);
    inside
}

fn value(attr: &Attr) -> Option<&str> {
    attr.value.as_deref().map(str::trim)
}

fn tab_index(el: &Element) -> Option<(&Attr, i32)> {
    let a = el.attr("tabindex").or_else(|| el.attr("tabIndex"))?;
    Some((a, value(a)?.parse().ok()?))
}

fn tab_stop(el: &Element) -> bool {
    let tag = |name| el.name_matches(&el.name, name);
    let enabled = |name| el.attr(name).is_some_and(|a| a.boolean != Some(false));
    if enabled("inert") || enabled("hidden") {
        return false;
    }
    let control = tag("button") || tag("input") || tag("select") || tag("textarea");
    if (control && enabled("disabled"))
        || (tag("input")
            && el
                .attr("type")
                .and_then(value)
                .is_some_and(|s| s.eq_ignore_ascii_case("hidden")))
    {
        return false;
    }
    if el.attr("tabindex").is_some() || el.attr("tabIndex").is_some() {
        return tab_index(el).is_some_and(|(_, n)| n >= 0);
    }
    control || ((tag("a") || tag("area")) && el.attr("href").is_some())
}

fn locks_zoom(content: &str) -> bool {
    content.split([',', ';']).any(|part| {
        let Some((key, raw)) = part.split_once('=') else {
            return false;
        };
        let v = raw.trim();
        if key.trim().eq_ignore_ascii_case("user-scalable") {
            v.eq_ignore_ascii_case("no") || v == "0"
        } else {
            key.trim().eq_ignore_ascii_case("maximum-scale")
                && v.parse::<f64>()
                    .is_ok_and(|scale| (0.0..2.0).contains(&scale))
        }
    })
}

fn field_message(size: &str) -> String {
    format!(
        "iPhone Safari may automatically zoom on focus at `{size}`. Use a rendered size of at least 16px"
    )
}

fn small_size(size: &str) -> bool {
    let size = size.trim().to_ascii_lowercase();
    let (value, threshold) = if let Some(px) = size.strip_suffix("px") {
        (px, 16.)
    } else if let Some(rem) = size.strip_suffix("rem") {
        (rem, 1.)
    } else {
        return size.parse::<f64>() == Ok(0.);
    };
    value
        .parse::<f64>()
        .is_ok_and(|n| (0.0..threshold).contains(&n))
}

fn small_field(el: &Element) -> Option<(&Attr, String)> {
    let tag = |name| el.name_matches(&el.name, name);
    if tag("input") {
        if let Some(kind) = el.attr("type").and_then(value)
            && !duxit_parsers::template::text_input_type(kind)
        {
            return None;
        }
    } else if !tag("textarea") && !tag("select") {
        return None;
    }

    if let Some(style) = el.attr("style")
        && let Some(size) = style
            .jsx_font_size
            .clone()
            .or_else(|| duxit_parsers::scss::inline_font_size(value(style)?))
    {
        return small_size(&size).then_some((style, size));
    }
    let class = el.attr("class").or_else(|| el.attr("className"))?;
    let token = value(class)?.split_ascii_whitespace().find(|token| {
        let name = token.trim_matches('!').split('/').next().unwrap_or("");
        matches!(name, "text-xs" | "text-sm")
            || name
                .strip_prefix("text-[")
                .and_then(|v| v.strip_suffix(']'))
                .is_some_and(small_size)
    })?;
    Some((class, token.to_string()))
}
