//! Static design checks. Each literal class list and each CSS declaration
//! block is independent. Never combine unrelated selectors or runtime states.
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
                    let key = match key {
                        "font" => "font-weight",
                        "text" => "font-size",
                        "tracking" => "letter-spacing",
                        "rounded" => "border-radius",
                        "transition" => "transition-property",
                        _ => "animation",
                    };
                    set(key, arbitrary.unwrap().replace('_', " "));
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
        let mut card_end = None;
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
            if let Some(list) = class.and_then(|a| a.value.as_deref()) {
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
            s.decorative = attr("aria-hidden") == Some("true") || s.has("decoration");
            s.sized = !s.has("w-auto")
                && !s.has("h-auto")
                && !s.has("size-auto")
                && ((attr("width").is_some() || s.prefix("w-"))
                    && (attr("height").is_some() || s.prefix("h-"))
                    || s.prefix("size-"));
            let card = s.has("card") || s.tag == "Card";
            s.nested_card = card
                && card_end.is_some_and(|end| {
                    src.get(end..el.span.start)
                        .is_some_and(|gap| gap.trim().is_empty())
                });
            card_end = if card && !src[el.span.start..el.span.end].ends_with("/>") {
                Some(el.span.end)
            } else {
                None
            };
            // Only literal leading text, never script bodies, expressions or adjacent siblings.
            if matches!(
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
            ) || s.heading()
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
            let Some((key, value)) = file.src[span.start..span.end].split_once(':') else {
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

// Ignore commas inside color and easing functions.
fn layers(value: &str) -> impl Iterator<Item = &str> {
    let mut depth = 0u32;
    value
        .split(move |c| match c {
            '(' => {
                depth += 1;
                false
            }
            ')' => {
                depth = depth.saturating_sub(1);
                false
            }
            ',' => depth == 0,
            _ => false,
        })
        .map(str::trim)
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
        let mut nums = layer.split_whitespace().filter_map(px);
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

fn loop_named(animation: &str, names: &[&str]) -> bool {
    layers(animation).any(|l| {
        let mut words = l.split_whitespace();
        words.clone().any(|v| names.contains(&v)) && words.any(|v| v == "infinite")
    })
}

fn infinite(s: &Scope) -> bool {
    ["animation", "animation-iteration-count"]
        .iter()
        .any(|key| layers(s.get(key)).any(|l| l.split_whitespace().any(|v| v == "infinite")))
}

fn shadow(s: &Scope) -> bool {
    s.classes.iter().any(|c| {
        c.strip_prefix("shadow-")
            .and_then(|v| v.split('-').next())
            .is_some_and(colored)
    }) || layers(s.get("box-shadow")).any(|l| l.split_whitespace().any(colored))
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
                ["transition-property", "transition"]
                    .iter()
                    .any(|key| layers(prop(key)).any(|l| l.split_whitespace().any(check)))
                    || (layout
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
            "no-animated-gradient" => {
                gradient(s)
                    && loop_named(
                        prop("animation"),
                        &[
                            "gradient",
                            "gradient-shift",
                            "gradient-slide",
                            "animated-gradient",
                        ],
                    )
            }
            "no-heading-shimmer" => s.heading() && s.has("animate-shimmer"),
            "no-floating-decoration" => s.decorative && s.has("animate-float"),
            "no-breathing-glow" => {
                loop_named(prop("animation"), &["glow", "pulse-glow", "breathing-glow"])
            }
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
                let value = prop(key)
                    .split(',')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .trim_matches(['\'', '"']);
                !value.is_empty()
                    && !value.starts_with("var(")
                    && distinct.insert(value)
                    && distinct.len() as f64 > limit(max)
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
                    && s.text.chars().any(|c| matches!(c,'🌀'..='🫿'|'☀'..='➿'))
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
                px(prop("border-radius")).is_some_and(|n| n < 999.)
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
            "no-unnecessary-pulse" => {
                !s.has("animate-none")
                    && layers(prop("animation"))
                        .any(|l| l.split_whitespace().any(|v| matches!(v, "pulse" | "ping")))
            }
            "no-infinite-animation" => {
                prop("animation");
                prop("animation-iteration-count");
                infinite(s)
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
