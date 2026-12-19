//! Checks for static markup and stylesheet facts shared by the framework parsers.

use super::{FileCtx, Hit};
use duxit_parsers::template::{Attr, Element, Names};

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
    for parsed in file.templates {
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
