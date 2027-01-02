//! Built-in checks: rules that are not a pattern, written in Rust. A rule
//! uses one with `builtin: <name>` in its check block and sets it up with
//! its options (front matter `options`, then `duxit.json`).

pub(crate) mod properties;
mod standard;
pub(crate) mod unslop;

use crate::engine::FileCtx;
use crate::index::{self, Index};
use serde_json::Value;
use std::collections::BTreeMap;

/// Every built-in check.
pub const NAMES: &[&str] = &[
    "no-px",
    "hover-needs-fallback",
    "reduced-motion",
    "menu-keys",
    "test-file-exists",
    "i18n-id-exists",
    "restricted-import",
    "custom-property-defined",
    "i18n-attribute-exists",
    "no-hidden-tabstop",
    "min-input-font-size",
    "no-javascript-url",
    "no-nested-light-dark",
    "no-positive-tabindex",
    "no-zoom-lock",
    "img-alt",
    "icon-button-name",
    "click-needs-button",
];

/// A rule can downgrade a safe edit to review-only, but never the reverse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    Safe(String),
    Review(String),
}

/// One finding and an optional replacement for its source range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub start: usize,
    pub end: usize,
    pub message: String,
    pub edit: Option<Edit>,
}

impl Hit {
    fn new(start: usize, end: usize, message: String) -> Self {
        Self {
            start,
            end,
            message,
            edit: None,
        }
    }
}

type Options = BTreeMap<String, Value>;

pub(crate) fn strings(options: &Options, key: &str) -> Vec<String> {
    options
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect()
}

pub(crate) fn validate_test_pattern(options: &Options, id: &str) -> crate::Result<()> {
    let pattern = options
        .get("pattern")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let filename = pattern.rsplit('/').next().unwrap();
    if pattern.contains(['\\', ':'])
        || pattern
            .split('/')
            .any(|part| matches!(part, "" | "." | ".."))
        || pattern.matches("{name}").count() != 1
        || !filename.contains("{name}")
        || filename
            .replace("{name}", "")
            .contains(['*', '?', '[', ']', '{', '}'])
    {
        return Err(crate::Error::new(format!(
            "{id}: options.pattern needs a project-relative glob with `{{name}}` in a literal filename, e.g. tests/**/{{name}}Test.ts"
        )));
    }
    crate::engine::globs(&[pattern.replace("{name}", "*")], id)?;
    Ok(())
}

pub fn run(name: &str, file: &FileCtx, options: &Options, index: &Index) -> Vec<Hit> {
    match name {
        "test-file-exists" => {
            let pattern = options["pattern"].as_str().expect("validated test pattern");
            if index.has_test(pattern, file.rel) {
                vec![]
            } else {
                vec![Hit::new(
                    0,
                    0,
                    format!("Missing test for {} matching `{pattern}`", file.rel),
                )]
            }
        }
        "no-px" => no_px(file, options),
        "hover-needs-fallback" => hover_needs_fallback(file, options),
        "reduced-motion" => reduced_motion(file),
        "menu-keys" => menu_keys(file, index),
        "i18n-id-exists" => i18n_id_exists(file, options, index),
        "restricted-import" => restricted_import(file, options),
        "custom-property-defined" => properties::defined(file, options, index),
        "i18n-attribute-exists"
        | "min-input-font-size"
        | "no-hidden-tabstop"
        | "no-javascript-url"
        | "no-nested-light-dark"
        | "no-positive-tabindex"
        | "no-zoom-lock"
        | "img-alt"
        | "icon-button-name"
        | "click-needs-button" => standard::run(name, file),
        _ => Vec::new(),
    }
}

/// Is `property` the `name` that a project allows, or a longhand of it?
/// `border` and `border-width` cover `border-top-width`. `border-radius` is
/// no part of `border`.
fn covers(name: &str, property: &str) -> bool {
    // Variables are case-sensitive, and `--line-height` is no part of `--line`.
    if name.starts_with("--") || name.starts_with('$') {
        return name == property;
    }
    let (name, property) = (name.to_ascii_lowercase(), property.to_ascii_lowercase());
    // Longhands that do not start with the name of their shorthand.
    let others: &[&str] = match name.as_str() {
        "columns" => &["column-width"],
        "contain-intrinsic-size" => &[
            "contain-intrinsic-width",
            "contain-intrinsic-height",
            "contain-intrinsic-inline-size",
            "contain-intrinsic-block-size",
        ],
        "font" => &["line-height"],
        "gap" => &["row-gap", "column-gap"],
        "inset" => &["top", "right", "bottom", "left"],
        _ => &[],
    };
    if name == property || others.contains(&property.as_str()) {
        return true;
    }
    let mut words = property.split('-');
    let mut wanted = name.split('-');
    words.next() == wanted.next()
        && wanted.all(|w| words.any(|word| word == w))
        && ["radius", "spacing", "offset", "border-image"]
            .iter()
            .all(|w| name.contains(w) || !property.contains(w))
}

/// `px` values. Options: `allow` (values kept, such as `1px`),
/// `allowProperties` (properties that keep any px value) and `base`
/// (the root font size in px, for the fix to `rem`). The fix is offered
/// only in declarations (not in `@media` queries, where `rem` ignores the
/// root font size) and only when the `rem` value is exact.
fn no_px(file: &FileCtx, options: &Options) -> Vec<Hit> {
    let allow: Vec<String> = strings(options, "allow");
    let properties = strings(options, "allowProperties");
    let base = options
        .get("base")
        .and_then(Value::as_f64)
        .filter(|b| *b > 0.0)
        // `html { font-size: 62.5% }` without a `base` for it: a rem is not
        // 16px here, so the fix would change every size.
        .filter(|b| *b != 16.0 || !file.sheet.is_some_and(|s| s.sets_root_font_size));
    let sheet = file.sheet.into_iter().flat_map(|s| &s.px);
    let script = file.module.into_iter().flat_map(|m| &m.style_px);
    sheet
        .chain(script)
        .filter_map(|px| {
            let text = &file.src[px.span.start..px.span.end];
            let property = px.property.as_deref().unwrap_or_default();
            if allow.iter().any(|a| a.eq_ignore_ascii_case(text))
                || properties.iter().any(|p| covers(p, property))
            {
                return None;
            }
            let rem = base
                .filter(|_| px.convertible)
                .and_then(|b| to_rem(&px.number, b));
            let message = match &rem {
                Some(r) => format!("`{text}` uses px; use `{r}`"),
                None => format!("`{text}` uses px; use rem"),
            };
            // `1px.5px` is two values: keep them apart.
            let touches = file.src[..px.span.start]
                .ends_with(|c: char| c.is_alphanumeric() || "-_".contains(c));
            Some(Hit {
                edit: rem.map(|r| Edit::Safe(if touches { format!(" {r}") } else { r })),
                ..Hit::new(px.span.start, px.span.end, message)
            })
        })
        .collect()
}

/// `12` px at base `16` → `0.75rem`; `None` when the result needs more
/// than 6 decimals (the fix would change the size).
fn to_rem(number: &str, base: f64) -> Option<String> {
    let n: f64 = number.parse().ok()?;
    if n == 0.0 {
        // Not `0`: in `calc()` and custom properties a bare 0 is a number.
        return Some("0rem".into());
    }
    let rem = n / base;
    let text = format!("{rem:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    let back: f64 = text.parse().ok()?;
    ((back * base - n).abs() < 1e-9).then(|| format!("{text}rem"))
}

/// A `:hover` rule that reveals something (sets one of `properties`,
/// default `opacity`, `visibility`, `display`) needs a `@media (hover:
/// none)` block in the same file, for touch screens.
fn hover_needs_fallback(file: &FileCtx, options: &Options) -> Vec<Hit> {
    let Some(sheet) = file.sheet else {
        return Vec::new();
    };
    if sheet.media_hover_none {
        return Vec::new();
    }
    let mut reveal = strings(options, "properties");
    if reveal.is_empty() {
        reveal = vec!["opacity".into(), "visibility".into(), "display".into()];
    }
    let opacity = |text: &str| -> Option<f64> {
        let (name, value) = text.split_once(':')?;
        if !name.trim().eq_ignore_ascii_case("opacity") {
            return None;
        }
        let value = value.trim().trim_end_matches("!important").trim();
        match value.strip_suffix('%') {
            Some(percent) => percent.parse::<f64>().ok().map(|p| p / 100.),
            None => value.parse().ok(),
        }
    };
    let text = |span: duxit_parsers::Span| &file.src[span.start..span.end];
    let on_hover = |span| {
        let mut all = sheet.hover_rules.iter().flat_map(|h| &h.properties);
        all.any(|p| p.span == span)
    };
    // Also `0.01`, but not a hover from 1 to 0.1.
    let hidden = sheet
        .declarations
        .iter()
        .filter(|d| !d.in_keyframes)
        .any(|d| opacity(text(d.span)).is_some_and(|v| v == 0. || (v <= 0.1 && !on_hover(d.span))));
    // `opacity: 0.8` only dims, unless the file hides something.
    let dims = |v: f64| v == 0. || (v < 1. && !hidden);
    sheet
        .hover_rules
        .iter()
        // Touch screens show no scrollbar that a pointer can hover.
        .filter(|h| !h.scrollbar)
        .filter_map(|h| {
            let p = h.properties.iter().find(|p| {
                reveal.contains(&p.name) && !opacity(text(p.span)).is_some_and(dims)
            })?;
            let p = &p.name;
            Some(Hit::new(
                h.span.start,
                h.span.end,
                format!(
                    "`:hover` sets `{p}`, but the file has no `@media (hover: none)` fallback for touch screens"
                ),
            ))
        })
        .collect()
}

/// A file with `transition` or `animation` must have a
/// `@media (prefers-reduced-motion ...)` query. Reported once, at the
/// first one. `none` and `animation-play-state: paused` stop motion.
fn reduced_motion(file: &FileCtx) -> Vec<Hit> {
    let Some(sheet) = file.sheet else {
        return Vec::new();
    };
    if sheet.media_reduced_motion {
        return Vec::new();
    }
    let first = sheet.motion.iter().find(|m| {
        let text = &file.src[m.span.start..m.span.end];
        let value = text.split_once(':').map_or("", |(_, v)| v);
        !matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "none" | "paused"
        )
    });
    first
        .map(|m| {
            Hit::new(
                m.span.start,
                m.span.end,
                format!(
                    "`{}` without a `@media (prefers-reduced-motion: reduce)` query in the file",
                    m.name
                ),
            )
        })
        .into_iter()
        .collect()
}

const MENU_ROLES: &[&str] = &[
    "menu",
    "menubar",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
];

/// `role="menu"` (and other menu roles) or `aria-haspopup="menu"` needs
/// arrow-key handling: a `(keydown...)` / `(keyup...)` binding in the
/// template, or key handling in the component's TypeScript (see
/// [`index::handles_keys`]).
fn menu_keys(file: &FileCtx, index: &Index) -> Vec<Hit> {
    let mut hits = Vec::new();
    for p in file.templates {
        let menus: Vec<Hit> = p
            .template
            .elements
            .iter()
            .filter_map(|el| {
                let attr = el.attrs.iter().find_map(|a| {
                    let raw = a.value.as_deref()?.trim();
                    let name = a.name.to_ascii_lowercase();
                    // A bound value is an expression: `[attr.role]="'menu'"`.
                    let bound = name.starts_with("[attr.");
                    let v = if bound { raw.trim_matches(['\'', '"']) } else { raw };
                    let plain = name.trim_start_matches("[attr.").trim_end_matches(']');
                    // `aria-haspopup="true"` means a menu.
                    let hit = (plain == "role" && MENU_ROLES.contains(&v))
                        || (plain == "aria-haspopup" && matches!(v, "menu" | "true"));
                    hit.then(|| format!("{}=\"{raw}\"", a.name))
                })?;
                Some(Hit::new(
                    p.pos(el.span.start),
                    p.pos(el.span.end),
                    format!(
                        "`<{}>` has `{attr}` but no arrow-key handling (`(keydown)` in the template or the component)",
                        el.name
                    ),
                ))
            })
            .collect();
        if menus.is_empty() {
            continue;
        }
        let in_template = p.template.elements.iter().any(|e| {
            e.attrs.iter().any(|a| {
                let n = a.name.to_ascii_lowercase();
                n.starts_with("(keydown") || n.starts_with("(keyup") || n.starts_with("on-key")
            })
        });
        let handled = in_template
            || match p.inline {
                Some(_) => index::handles_keys(file.src),
                None => index.component_handles_keys(&file.path),
            };
        if !handled {
            hits.extend(menus);
        }
    }
    hits
}

/// Every `@@id` in an `i18n` / `i18n-*` attribute exists in every XLF file
/// of the file's project: the XLF files (matching the option `files`) under
/// the nearest folder above the file that has any. In a monorepo each app
/// keeps its own translations.
fn i18n_id_exists(file: &FileCtx, options: &Options, index: &Index) -> Vec<Hit> {
    let ids: Vec<(usize, usize, &str)> = file
        .templates
        .iter()
        .flat_map(|p| {
            p.template.elements.iter().flat_map(move |el| {
                el.attrs.iter().filter_map(move |a| {
                    let n = a.name.to_ascii_lowercase();
                    if n != "i18n" && !n.starts_with("i18n-") {
                        return None;
                    }
                    let v = a.value.as_deref()?;
                    let at = v.find("@@")?;
                    let vs = a.value_span?;
                    let id_start = vs.start + at + 2;
                    let id = v[at + 2..].trim();
                    Some((p.pos(id_start - 2), p.pos(vs.end), id))
                })
            })
        })
        .filter(|(_, _, id)| !id.is_empty())
        .collect();
    if ids.is_empty() {
        return Vec::new();
    }
    let mut xlfs: Vec<(String, Vec<String>)> = index
        .files(&strings(options, "files"))
        .into_iter()
        .filter_map(|p| {
            let rel = p
                .strip_prefix(index.root())
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            index.facts(&p).map(|f| (rel, f.ids))
        })
        .collect();
    let mut dir = file.rel;
    while let Some(i) = dir.rfind('/') {
        dir = &dir[..i];
        let under = |rel: &str| rel.starts_with(dir) && rel[dir.len()..].starts_with('/');
        if xlfs.iter().any(|(rel, _)| under(rel)) {
            xlfs.retain(|(rel, _)| under(rel));
            break;
        }
    }
    let mut hits = Vec::new();
    for (start, end, id) in ids {
        let missing: Vec<&str> = xlfs
            .iter()
            .filter(|(_, ids)| !ids.iter().any(|i| i == id))
            .map(|(rel, _)| rel.as_str())
            .collect();
        if !missing.is_empty() {
            hits.push(Hit::new(
                start,
                end,
                format!("`@@{id}` is missing in {}", missing.join(", ")),
            ));
        }
    }
    hits
}

/// Imports listed in the option `paths`: each a module specifier, or
/// `{ "name": "...", "message": "..." }`. A specifier also matches its
/// subpaths.
fn restricted_import(file: &FileCtx, options: &Options) -> Vec<Hit> {
    let Some(module) = file.module else {
        return Vec::new();
    };
    let paths: Vec<(String, Option<String>)> = options
        .get("paths")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| match v {
            Value::String(s) => Some((s.clone(), None)),
            Value::Object(o) => Some((
                o.get("name")?.as_str()?.to_string(),
                o.get("message").and_then(Value::as_str).map(str::to_string),
            )),
            _ => None,
        })
        .collect();
    module
        .imports
        .iter()
        .filter_map(|i| {
            let (name, message) = paths
                .iter()
                .find(|(name, _)| crate::pattern::import_matches(name, &i.source))?;
            let mut text = format!("`{}` may not be imported here", i.source);
            if name != &i.source {
                text = format!("{text} (`{name}` is restricted)");
            }
            if let Some(m) = message {
                text = format!("{text}: {m}");
            }
            Some(Hit::new(i.span.start, i.span.end, text))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{covers, to_rem};

    #[test]
    fn shorthands_cover_their_longhands() {
        for (name, property) in [
            ("border", "border-top-width"),
            ("border-width", "border-top-width"),
            ("border-radius", "border-top-left-radius"),
            ("gap", "row-gap"),
            ("inset", "left"),
            ("font", "font-size"),
            ("font", "line-height"),
            ("columns", "column-width"),
            ("background", "background-image"),
            ("mask", "mask-image"),
            ("contain-intrinsic-size", "contain-intrinsic-height"),
            ("margin", "MARGIN-INLINE-START"),
            ("--line", "--line"),
        ] {
            assert!(covers(name, property), "{name} {property}");
        }
        for (name, property) in [
            ("border", "border-top-left-radius"),
            ("border", "border-image-width"),
            ("border-width", "border-radius"),
            ("outline", "outline-offset"),
            ("margin", "scroll-margin"),
            ("width", "max-width"),
            ("--line", "--line-height"),
            ("--space", "--Space"),
            ("$space", "$Space"),
            ("columns", "column-gap"),
        ] {
            assert!(!covers(name, property), "{name} {property}");
        }
    }

    #[test]
    fn rem_fix_is_exact_or_none() {
        assert_eq!(to_rem("4", 16.0).as_deref(), Some("0.25rem"));
        assert_eq!(to_rem("-24", 16.0).as_deref(), Some("-1.5rem"));
        assert_eq!(to_rem("16", 16.0).as_deref(), Some("1rem"));
        assert_eq!(to_rem("0", 16.0).as_deref(), Some("0rem"));
        assert_eq!(to_rem("1", 14.0), None);
        assert_eq!(to_rem("0.5", 16.0).as_deref(), Some("0.03125rem"));
        assert_eq!(to_rem("-.25", 16.0).as_deref(), Some("-0.015625rem"));
        assert_eq!(to_rem(".1", 16.0).as_deref(), Some("0.00625rem"));
        assert_eq!(to_rem("0.01", 16.0).as_deref(), Some("0.000625rem"));
        assert_eq!(to_rem("0.001", 16.0), None, "0.0000625 needs 7 decimals");
    }
}
