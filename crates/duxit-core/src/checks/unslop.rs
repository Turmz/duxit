//! Static design checks. Each literal class list and each CSS declaration
//! block is independent. Never combine unrelated selectors or runtime states.
use super::standard::{bound, written};
use super::{FileCtx, Hit, Options};
use duxit_parsers::Span;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(crate) struct Scope {
    span: Span,
    tag: String,
    text: String,
    classes: BTreeSet<String>,
    props: BTreeMap<String, (String, Span)>,
    placeholder: Option<Span>,
    decorative: bool,
    nested_card: bool,
    sized: bool,
    /// A control without its outline and without another focus style.
    focus_hidden: bool,
    in_keyframes: bool,
}

impl Scope {
    fn has(&self, name: &str) -> bool {
        self.classes.contains(name)
    }
    fn prefix(&self, prefix: &str) -> bool {
        self.classes.iter().any(|c| c.starts_with(prefix))
    }
    fn get(&self, key: &str) -> &str {
        self.props.get(key).map_or("", |(v, _)| v.as_str())
    }
    fn heading(&self) -> bool {
        matches!(self.tag.as_str(), "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
    }

    fn utility(&mut self, class: &str) {
        let c = class.trim_matches('!');
        let mut set = |k: &str, v: String| {
            self.props.insert(k.into(), (v, self.span));
        };
        if let Some(weight) = [
            "thin",
            "extralight",
            "light",
            "normal",
            "medium",
            "semibold",
            "bold",
            "extrabold",
            "black",
        ]
        .iter()
        .position(|w| c.strip_prefix("font-") == Some(w))
        {
            set("font-weight", ((weight + 1) * 100).to_string());
        }
        match c {
            "font-sans" | "font-serif" | "font-mono" => set("font-family", c.into()),
            "text-xs" => set("font-size", "12px".into()),
            "text-sm" => set("font-size", "14px".into()),
            "tracking-tight" | "tracking-tighter" => set("letter-spacing", "-0.025em".into()),
            "tracking-wide" | "tracking-wider" | "tracking-widest" => {
                set("letter-spacing", "0.05em".into())
            }
            "uppercase" => set("text-transform", "uppercase".into()),
            "transition-all" => set("transition-property", "all".into()),
            "bg-clip-text" => set("background-clip", "text".into()),
            "animate-pulse" | "animate-ping" | "animate-spin" | "animate-bounce" => {
                set("animation", format!("{} 1s infinite", &c[8..]))
            }
            "rounded" => set("border-radius", "4px".into()),
            "rounded-sm" => set("border-radius", "4px".into()),
            "rounded-md" => set("border-radius", "6px".into()),
            "rounded-lg" => set("border-radius", "8px".into()),
            "rounded-xl" => set("border-radius", "12px".into()),
            "rounded-2xl" => set("border-radius", "16px".into()),
            "rounded-3xl" => set("border-radius", "24px".into()),
            _ => {}
        }
        if let Some((key, value)) = c.split_once('-') {
            let arbitrary = value.strip_prefix('[').and_then(|v| v.strip_suffix(']'));
            let size = || {
                arbitrary
                    .map(str::to_owned)
                    .or_else(|| value.parse::<f64>().ok().map(|n| format!("{}px", n * 4.)))
            };
            match key {
                "p" | "px" | "py" | "pt" | "pb" | "pl" | "pr" | "m" | "mx" | "my" | "mt" | "mb"
                | "ml" | "mr" | "gap" => {
                    if let Some(v) = size() {
                        set(&format!("spacing-{key}"), v);
                    }
                }
                "h" | "size" => {
                    if let Some(v) = size() {
                        set("height", v);
                    }
                }
                "duration" => {
                    if let Some(v) = arbitrary {
                        set("transition-duration", v.into());
                    } else if value.parse::<u32>().is_ok() {
                        set("transition-duration", format!("{value}ms"));
                    }
                }
                "font" | "text" | "tracking" | "rounded" | "transition" | "animate"
                    if arbitrary.is_some() =>
                {
                    let v = arbitrary.unwrap().replace('_', " ");
                    let key = match key {
                        "font" if v.parse::<f64>().is_ok() => "font-weight",
                        "font" => "font-family",
                        "text" if px(&v).is_some() => "font-size",
                        "text" => return,
                        "tracking" => "letter-spacing",
                        "rounded" => "border-radius",
                        "transition" => "transition-property",
                        _ => "animation",
                    };
                    set(key, v);
                }
                _ => {}
            }
        }
    }
}

fn scopes(file: &FileCtx) -> Vec<Scope> {
    let mut out = Vec::new();
    for parsed in file.templates {
        let src = parsed.inline.as_ref().map_or(file.src, |t| t.text());
        let mut cards = BTreeSet::new();
        for el in &parsed.template.elements {
            let attr = |name| el.attr(name).and_then(|a| a.value.as_deref());
            let class = el.attr("class").or_else(|| el.attr("className"));
            let span = class.map_or(el.span, |a| a.span);
            let mut s = Scope {
                tag: el.name.clone(),
                span: Span::new(parsed.pos(span.start), parsed.pos(span.end)),
                ..Default::default()
            };
            if el.names == duxit_parsers::template::Names::Html {
                s.tag.make_ascii_lowercase();
            }
            if let Some(list) = class.and_then(|a| a.value.as_deref())
                && !list.contains("{{")
            {
                for c in list
                    .split_ascii_whitespace()
                    .filter(|c| !c.contains(':') && !c.contains(['{', '}']))
                {
                    s.utility(c);
                    s.classes.insert(c.trim_matches('!').to_owned());
                }
            }
            if s.tag == "a"
                && let Some(href) = attr("href")
            {
                let placeholder = matches!(
                    href.trim()
                        .trim_end_matches(';')
                        .replace(' ', "")
                        .to_ascii_lowercase()
                        .as_str(),
                    "" | "#" | "javascript:void(0)" | "javascript:"
                );
                if placeholder && let Some(a) = el.attr("href") {
                    s.placeholder =
                        Some(Span::new(parsed.pos(a.span.start), parsed.pos(a.span.end)));
                }
            }
            if matches!(
                s.tag.as_str(),
                "a" | "button" | "input" | "select" | "textarea"
            ) && !bound(el, "tabindex").is_some_and(|a| matches!(written(a, src), "-1" | "{-1}"))
                && let Some(class) = class
                && let Some(list) = class.value.as_deref()
                && !list.contains("{{")
            {
                let removes = |c: &str| {
                    let (variant, c) = c.rsplit_once(':').unwrap_or(("focus", c));
                    matches!(c.trim_matches('!'), "outline-none" | "outline-hidden")
                        && variant.contains("focus")
                };
                // `:class`, `[ngClass]` and `class:focus-ring` can add the style.
                let elsewhere = el.attrs.iter().any(|a| {
                    a.span != class.span
                        && a.name.to_ascii_lowercase().contains("class")
                        && src[a.span.start..a.span.end].contains("focus")
                });
                s.focus_hidden = !elsewhere
                    && list.split_ascii_whitespace().any(removes)
                    && !list
                        .split_ascii_whitespace()
                        .any(|c| c.contains("focus") && !removes(c));
            }
            s.decorative = attr("aria-hidden") == Some("true") || s.has("decoration");
            s.sized = !s.has("w-auto")
                && !s.has("h-auto")
                && !s.has("size-auto")
                && ((attr("width").is_some() || s.prefix("w-"))
                    && (attr("height").is_some() || s.prefix("h-"))
                    || s.prefix("size-"));
            let card = s.has("card") || s.tag == "Card";
            if card {
                s.nested_card = el
                    .parent_start
                    .is_some_and(|parent| cards.contains(&parent));
                cards.insert(el.span.start);
            }
            // Only literal leading text, never script bodies, expressions or adjacent siblings.
            if !src[el.span.start..el.span.end].ends_with("/>")
                && (matches!(
                    s.tag.as_str(),
                    "button"
                        | "label"
                        | "a"
                        | "span"
                        | "p"
                        | "li"
                        | "option"
                        | "small"
                        | "strong"
                        | "div"
                ) || s.heading())
            {
                let text = src[el.span.end..]
                    .split(['<', '{'])
                    .next()
                    .unwrap_or("")
                    .trim();
                s.text = text.into();
            }
            out.push(s);
        }
    }
    if let Some(sheet) = file.sheet {
        let mut blocks = BTreeMap::new();
        for decl in &sheet.declarations {
            let span = decl.span;
            let Some((key, value)) = decl
                .uncommented
                .as_deref()
                .unwrap_or(&file.src[span.start..span.end])
                .split_once(':')
            else {
                continue;
            };
            let scope = blocks.entry(decl.block).or_insert_with(|| Scope {
                in_keyframes: decl.in_keyframes,
                span,
                ..Default::default()
            });
            let value = value
                .trim()
                .trim_end_matches("!important")
                .trim()
                .to_ascii_lowercase();
            scope
                .props
                .insert(key.trim().to_ascii_lowercase(), (value, span));
        }
        out.extend(blocks.into_values());
    }
    out
}

fn px(v: &str) -> Option<f64> {
    if v == "0" {
        Some(0.)
    } else if let Some(v) = v.strip_suffix("rem") {
        v.parse::<f64>().ok().map(|n| n * 16.)
    } else {
        v.strip_suffix("px")?.parse().ok()
    }
}

fn ms(v: &str) -> Option<f64> {
    if let Some(v) = v.strip_suffix("ms") {
        v.parse().ok()
    } else {
        v.strip_suffix('s')?.parse::<f64>().ok().map(|n| n * 1000.)
    }
}

// Only split at the top level, preserving quoted names and easing functions.
fn parts(value: &str, separator: fn(char) -> bool) -> impl Iterator<Item = &str> + Clone {
    let mut depth = 0u32;
    let mut quote = None;
    let mut escaped = false;
    value
        .split(move |c| {
            if escaped {
                escaped = false;
                return false;
            }
            if c == '\\' {
                escaped = true;
                return false;
            }
            if let Some(q) = quote {
                if c == q {
                    quote = None;
                }
                return false;
            }
            match c {
                '"' | '\'' => quote = Some(c),
                '(' => depth += 1,
                ')' => depth = depth.saturating_sub(1),
                _ => return depth == 0 && separator(c),
            }
            false
        })
        .map(str::trim)
        .filter(|v| !v.is_empty())
}

fn layers(value: &str) -> impl Iterator<Item = &str> + Clone {
    parts(value, |c| c == ',')
}
fn words(value: &str) -> impl Iterator<Item = &str> + Clone {
    parts(value, char::is_whitespace)
}

// If all components are times, timing functions or behavior keywords,
// the omitted transition property defaults to all. Leave variables unknown.
fn implicit_all(item: &str) -> bool {
    words(item).all(|v| {
        ms(v).is_some()
            || matches!(
                v,
                "ease"
                    | "ease-in"
                    | "ease-out"
                    | "ease-in-out"
                    | "linear"
                    | "step-start"
                    | "step-end"
                    | "normal"
                    | "allow-discrete"
            )
            || ["cubic-bezier(", "steps(", "linear("]
                .iter()
                .any(|f| v.starts_with(f))
    })
}

fn colored(v: &str) -> bool {
    if let Some(hex) = v.strip_prefix('#')
        && hex.bytes().all(|c| c.is_ascii_hexdigit())
        && matches!(hex.len(), 3 | 4 | 6 | 8)
    {
        let n = if hex.len() > 4 { 2 } else { 1 };
        return hex[..n] != hex[n..2 * n] || hex[n..2 * n] != hex[2 * n..3 * n];
    }
    matches!(
        v,
        "red"
            | "blue"
            | "green"
            | "yellow"
            | "purple"
            | "orange"
            | "pink"
            | "cyan"
            | "magenta"
            | "lime"
            | "teal"
            | "indigo"
            | "violet"
            | "fuchsia"
            | "sky"
            | "emerald"
            | "rose"
            | "amber"
    )
}

fn glow(value: &str) -> bool {
    layers(value).any(|layer| {
        if !words(layer).any(colored) {
            return false;
        }
        let mut nums = words(layer).filter_map(px);
        nums.next() == Some(0.) && nums.next() == Some(0.) && nums.next().is_some_and(|v| v > 0.)
    })
}

fn gradient(s: &Scope) -> bool {
    s.prefix("bg-gradient-to-")
        || s.prefix("bg-linear-")
        || s.prefix("bg-radial")
        || s.prefix("bg-conic-")
        || ["background", "background-image"].iter().any(|k| {
            layers(s.get(k)).any(|l| {
                ["linear-gradient(", "radial-gradient(", "conic-gradient("]
                    .iter()
                    .any(|p| l.starts_with(p))
            })
        })
}

fn layout_property(key: &str) -> bool {
    matches!(
        key,
        "width"
            | "height"
            | "top"
            | "left"
            | "right"
            | "bottom"
            | "margin"
            | "padding"
            | "max-height"
            | "max-width"
            | "min-height"
            | "min-width"
    ) || key.starts_with("margin-")
        || key.starts_with("padding-")
}

// A shorthand resets earlier longhands. Later longhand lists repeat to
// match the number of animation names, truncating any extra counts.
fn loops(s: &Scope, names: &[&str]) -> bool {
    let shorthand = s.props.get("animation");
    let later = |key: &str| {
        s.props
            .get(key)
            .filter(|(_, span)| shorthand.is_none_or(|(_, base)| span.start > base.start))
            .map(|(v, _)| v.as_str())
    };
    let name_list = later("animation-name");
    let counts = later("animation-iteration-count");

    let mut iterations = layers(counts.unwrap_or("")).cycle();
    let mut fallback = layers(s.get("animation")).cycle();
    layers(name_list.unwrap_or_else(|| s.get("animation"))).any(|item| {
        let infinite = if let Some(count) = iterations.next() {
            count == "infinite"
        } else {
            fallback
                .next()
                .is_some_and(|v| words(v).any(|w| w == "infinite"))
        };
        infinite
            && item != "none"
            && (names.is_empty()
                || words(item).any(|v| names.contains(&v.trim_matches(['\'', '"']))))
    })
}

fn shadow(s: &Scope) -> bool {
    let blurred = [
        "shadow",
        "shadow-sm",
        "shadow-md",
        "shadow-lg",
        "shadow-xl",
        "shadow-2xl",
    ]
    .iter()
    .any(|c| s.has(c));
    blurred
        && s.classes.iter().any(|c| {
            c.strip_prefix("shadow-")
                .and_then(|v| v.split('-').next())
                .is_some_and(colored)
        })
        || layers(s.get("box-shadow")).any(|l| {
            words(l).any(colored) && words(l).filter_map(px).nth(2).is_some_and(|blur| blur > 0.)
        })
}

fn tracked(s: &Scope) -> Option<f64> {
    let value = s.get("letter-spacing");
    px(value).or_else(|| value.strip_suffix("em")?.parse().ok())
}

pub(crate) fn run(id: &str, file: &FileCtx, opts: &Options, message: &str) -> Vec<Hit> {
    let mut hits = Vec::new();
    let mut distinct = BTreeSet::new();
    let mut count = 0;
    let limit = |key: &str| opts.get(key).and_then(|v| v.as_f64()).unwrap_or_default();
    let off_scale = |v: &str| {
        v.split_whitespace().filter_map(px).any(|n| {
            n != 0.
                && opts
                    .get("scale")
                    .and_then(|v| v.as_array())
                    .is_some_and(|scale| !scale.iter().any(|v| v.as_f64() == Some(n.abs())))
        })
    };
    for s in file.design.get_or_init(|| scopes(file)) {
        let mut at = s.span;
        let mut prop = |key: &str| {
            if let Some((v, span)) = s.props.get(key) {
                at = *span;
                v.as_str()
            } else {
                ""
            }
        };
        let flag = match id {
            "no-gradient-text" => {
                gradient(s)
                    && (prop("background-clip") == "text"
                        || prop("-webkit-background-clip") == "text")
            }
            "no-heavy-type" => {
                let w = prop("font-weight");
                (if w == "bold" {
                    Some(700.)
                } else {
                    w.parse::<f64>().ok()
                })
                .is_some_and(|w| w > limit("maxWeight"))
            }
            "no-tracked-uppercase" => {
                prop("text-transform") == "uppercase" && tracked(s).is_some_and(|n| n > 0.)
            }
            "no-transition-all" | "no-layout-animation" => {
                let layout = id == "no-layout-animation";
                let check = |v: &str| {
                    if layout {
                        layout_property(v)
                    } else {
                        v == "all"
                    }
                };
                let key = if s.props.get("transition-property").is_some_and(|(_, span)| {
                    s.props
                        .get("transition")
                        .is_none_or(|(_, base)| span.start > base.start)
                }) {
                    "transition-property"
                } else {
                    "transition"
                };
                layers(prop(key)).any(|l| {
                    words(l).any(check) || (!layout && key == "transition" && implicit_all(l))
                }) || (layout
                    && s.in_keyframes
                    && s.props.iter().any(|(k, (_, span))| {
                        if layout_property(k) {
                            at = *span;
                            true
                        } else {
                            false
                        }
                    }))
            }
            "no-negative-small-tracking" => {
                px(prop("font-size")).is_some_and(|v| v <= limit("maxSize"))
                    && tracked(s).is_some_and(|n| n < 0.)
            }
            "no-text-glow" => glow(prop("text-shadow")),
            "no-gradient-wordmark" => s.has("wordmark") && gradient(s),
            "no-animated-gradient" | "no-breathing-glow" | "no-infinite-animation" => {
                prop("animation");
                prop("animation-iteration-count");
                prop("animation-name");
                match id {
                    "no-animated-gradient" => {
                        gradient(s)
                            && loops(
                                s,
                                &[
                                    "gradient",
                                    "gradient-shift",
                                    "gradient-slide",
                                    "animated-gradient",
                                ],
                            )
                    }
                    "no-breathing-glow" => loops(s, &["glow", "pulse-glow", "breathing-glow"]),
                    _ => loops(s, &[]),
                }
            }
            "no-heading-shimmer" => s.heading() && s.has("animate-shimmer"),
            "no-floating-decoration" => s.decorative && s.has("animate-float"),
            "no-stretched-images" => s.tag == "img" && s.sized && s.has("object-fill"),
            "no-placeholder-links" => s.placeholder.is_some_and(|span| {
                at = span;
                true
            }),
            "no-decorative-gradient" => {
                prop("background");
                prop("background-image");
                gradient(s)
                    && s.get("background-clip") != "text"
                    && s.get("-webkit-background-clip") != "text"
            }
            "no-colored-shadow" => {
                prop("box-shadow");
                shadow(s)
            }
            "no-excessive-shadow" => {
                layers(prop("box-shadow")).filter(|v| !v.is_empty()).count() as f64
                    > limit("maxLayers")
            }
            "no-glassmorphism" => {
                (s.prefix("backdrop-blur")
                    && !s.has("backdrop-blur-none")
                    && s.classes
                        .iter()
                        .any(|c| c.starts_with("bg-") && c.contains('/')))
                    || (prop("backdrop-filter").contains("blur(")
                        && ["background", "background-color"]
                            .iter()
                            .any(|k| s.get(k).starts_with("rgba(")))
            }
            "no-neon-border" => {
                prop("box-shadow");
                shadow(s)
                    && (s.classes.iter().any(|c| {
                        c.strip_prefix("border-")
                            .and_then(|v| v.split('-').next())
                            .is_some_and(colored)
                    }) || (glow(s.get("box-shadow"))
                        && ["border", "border-color"]
                            .iter()
                            .any(|k| s.get(k).split_whitespace().any(colored))))
            }
            "no-background-blob" => {
                s.has("absolute")
                    && s.has("rounded-full")
                    && s.prefix("blur-")
                    && !s.has("blur-none")
                    && s.prefix("bg-")
            }
            "no-excessive-font-families" | "no-excessive-font-weights" => {
                let (key, max) = if id == "no-excessive-font-families" {
                    ("font-family", "maxFamilies")
                } else {
                    ("font-weight", "maxWeights")
                };
                let value = layers(prop(key)).next().unwrap_or("");
                let value = match value {
                    "" | "inherit" | "initial" | "unset" | "revert" | "revert-layer" => continue,
                    "serif" | "sans-serif" | "monospace" | "system-ui" | "cursive" | "fantasy"
                    | "ui-serif" | "ui-sans-serif" | "ui-monospace" | "ui-rounded" | "math"
                    | "emoji" | "fangsong" => continue,
                    "normal" if key == "font-weight" => "400",
                    "bold" if key == "font-weight" => "700",
                    v if v.starts_with("var(") => continue,
                    v => v.trim_matches(['\'', '"']),
                };
                distinct.insert(value.to_ascii_lowercase()) && distinct.len() as f64 > limit(max)
            }
            "no-italic-heading" => s.heading() && s.has("italic"),
            "no-uppercase-heading" => {
                s.heading()
                    && (s.has("uppercase")
                        || (s.text.chars().filter(|c| c.is_uppercase()).count() >= 5
                            && !s.text.chars().any(|c| c.is_lowercase())))
            }
            "no-emoji-label" => {
                matches!(s.tag.as_str(), "button" | "a" | "label" | "option")
                    && s.text
                        .chars()
                        .any(|c| matches!(c, '🀀'..='🫿' | '☀' | '⚡' | '✨' | '❤'))
            }
            "no-ai-buzzwords" => {
                !s.text.is_empty()
                    && opts
                        .get("phrases")
                        .and_then(|v| v.as_array())
                        .is_some_and(|phrases| {
                            let text = s.text.to_lowercase();
                            phrases
                                .iter()
                                .filter_map(|v| v.as_str())
                                .any(|p| !p.is_empty() && text.contains(&p.to_lowercase()))
                        })
            }
            "no-decorative-sparkles" => s.text.contains(['✨', '✦', '✧']),
            "consistent-spacing" => s.props.iter().any(|(k, (v, span))| {
                if (matches!(
                    k.as_str(),
                    "padding" | "margin" | "gap" | "row-gap" | "column-gap"
                ) || k.starts_with("padding-")
                    || k.starts_with("margin-")
                    || k.starts_with("spacing-"))
                    && off_scale(v)
                {
                    at = *span;
                    true
                } else {
                    false
                }
            }),
            "consistent-radius" => {
                px(prop("border-radius")).is_some_and(|n| n < 32.)
                    && off_scale(s.get("border-radius"))
            }
            "consistent-control-height" => {
                matches!(s.tag.as_str(), "button" | "input" | "select" | "textarea")
                    && off_scale(prop("height"))
            }
            "no-excessive-pill" | "no-excessive-divider" => {
                let pills = id == "no-excessive-pill";
                if (pills
                    && matches!(s.tag.as_str(), "span" | "a" | "button" | "label")
                    && s.has("rounded-full"))
                    || (!pills && s.tag == "hr")
                {
                    count += 1;
                    count as f64 > limit(if pills { "maxPills" } else { "maxDividers" })
                } else {
                    false
                }
            }
            "no-nested-card" => s.nested_card,
            "visible-focus" => s.focus_hidden,
            "no-arbitrary-z-index" => s.classes.iter().any(|c| {
                c.trim_start_matches('-')
                    .strip_prefix("z-[")
                    .and_then(|v| v.strip_suffix(']'))
                    .is_some_and(|v| v.parse::<i32>().is_ok())
            }),
            "no-screen-height" => {
                // A dynamic `max-height` already keeps it on the screen.
                let dynamic = |v: &str| v.contains("dvh") || v.contains("svh");
                (s.has("h-screen") || prop("height") == "100vh")
                    && !dynamic(s.get("max-height"))
                    && !s.classes.iter().any(|c| c.contains("h-") && dynamic(c))
            }
            "no-unnecessary-pulse" => {
                !s.has("animate-none")
                    && layers(prop("animation"))
                        .any(|l| l.split_whitespace().any(|v| matches!(v, "pulse" | "ping")))
            }
            "no-excessive-duration" => ["transition", "transition-duration"].iter().any(|k| {
                layers(prop(k)).any(|l| {
                    l.split_whitespace()
                        .find_map(ms)
                        .is_some_and(|n| n > limit("maxMs"))
                })
            }),
            _ => false,
        };
        if flag {
            let detail = match id {
                "no-heavy-type" => format!(
                    "Use font weight {} or lighter (found {})",
                    limit("maxWeight"),
                    s.get("font-weight")
                ),
                "no-excessive-duration" => {
                    format!("Keep transitions at or below {}ms", limit("maxMs"))
                }
                _ => message.to_owned(),
            };
            hits.push(Hit::new(at.start, at.end, detail));
        }
    }
    hits
}
