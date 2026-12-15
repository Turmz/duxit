//! The pattern engine (v1): the `check` block of a rule.
//!
//! A check block has one line per pattern: `<target>: <selectors>`. Phase 1
//! has one target:
//!
//! ```text
//! template.element: input[type=checkbox], input[type=radio]
//! ```
//!
//! Selectors are a small subset of CSS: an element name or `*`, then zero
//! or more attribute tests: `[name]`, `[name=value]`, `[name="value"]`, and
//! binding names in brackets (`[[checked]]`, `[[(ngModel)]]`),
//! an optional `i` (ignore case) or `s` (exact case) flag before `]`. Names
//! match ASCII case-insensitively, as in HTML. Values match exactly, except
//! for the attributes that HTML lists as case-insensitive (`type`, `dir`,
//! `method`, ...), as CSS does for HTML documents.

use crate::{Error, Result};
use duxit_parsers::template::Element;

/// A parsed check block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub patterns: Vec<Pattern>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pattern {
    /// `template.element: <selectors>`
    TemplateElement(Vec<Selector>),
}

/// One selector of a comma list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selector {
    /// The selector as written, for messages.
    pub text: String,
    /// `None` for `*`.
    pub element: Option<String>,
    pub attrs: Vec<AttrTest>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttrTest {
    pub name: String,
    pub value: Option<String>,
    pub ignore_case: bool,
}

/// Targets the engine knows, for error messages.
pub const TARGETS: &[&str] = &["template.element"];

impl Check {
    /// Parse a check block. Blank lines and lines starting with `#` are
    /// skipped.
    pub fn parse(text: &str) -> Result<Self> {
        let mut patterns = Vec::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let at = |msg: String| Error::new(format!("check line {}: {msg}", n + 1));
            let Some((target, rest)) = line.split_once(':') else {
                return Err(at(format!(
                    "expected `<target>: <pattern>`, found `{line}`"
                )));
            };
            match target.trim() {
                "template.element" => {
                    patterns.push(Pattern::TemplateElement(parse_selectors(rest).map_err(at)?));
                }
                other => {
                    return Err(at(format!(
                        "unknown target `{other}` (known: {})",
                        TARGETS.join(", ")
                    )));
                }
            }
        }
        if patterns.is_empty() {
            return Err(Error::new("check block has no pattern"));
        }
        Ok(Self { patterns })
    }
}

impl Selector {
    pub fn matches(&self, el: &Element) -> bool {
        if let Some(name) = &self.element
            && !name.eq_ignore_ascii_case(&el.name)
        {
            return false;
        }
        self.attrs.iter().all(|t| {
            el.attrs.iter().any(|a| {
                a.name.eq_ignore_ascii_case(&t.name)
                    && match (&t.value, &a.value) {
                        (None, _) => true,
                        (Some(want), Some(got)) if t.ignore_case => want.eq_ignore_ascii_case(got),
                        (Some(want), Some(got)) => want == got,
                        (Some(_), None) => false,
                    }
            })
        })
    }
}

/// HTML attributes whose values selectors match case-insensitively
/// (HTML Living Standard, "Case-sensitivity of selectors").
const CASE_INSENSITIVE_ATTRS: &[&str] = &[
    "accept",
    "accept-charset",
    "align",
    "alink",
    "axis",
    "bgcolor",
    "charset",
    "checked",
    "clear",
    "codetype",
    "color",
    "compact",
    "declare",
    "defer",
    "dir",
    "direction",
    "disabled",
    "enctype",
    "face",
    "frame",
    "hreflang",
    "http-equiv",
    "lang",
    "language",
    "link",
    "media",
    "method",
    "multiple",
    "nohref",
    "noresize",
    "noshade",
    "nowrap",
    "readonly",
    "rel",
    "rev",
    "rules",
    "scope",
    "scrolling",
    "selected",
    "shape",
    "target",
    "text",
    "type",
    "valign",
    "valuetype",
    "vlink",
];

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.')
}

fn is_attr_name_char(c: char) -> bool {
    is_name_char(c) || matches!(c, '@' | '#' | '(' | ')' | '*')
}

fn parse_selectors(text: &str) -> std::result::Result<Vec<Selector>, String> {
    let mut out = Vec::new();
    for part in split_top_level_commas(text) {
        let part = part.trim();
        if part.is_empty() {
            return Err(format!("empty selector in `{}`", text.trim()));
        }
        out.push(parse_selector(part)?);
    }
    Ok(out)
}

fn split_top_level_commas(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut depth, mut quote, mut start) = (0usize, None, 0);
    for (i, c) in text.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '[') => depth += 1,
            (None, ']') => depth = depth.saturating_sub(1),
            (None, ',') if depth == 0 => {
                parts.push(&text[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&text[start..]);
    parts
}

fn parse_selector(text: &str) -> std::result::Result<Selector, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    let element = if chars.first() == Some(&'*') {
        i = 1;
        None
    } else {
        let start = i;
        while i < chars.len() && is_name_char(chars[i]) {
            i += 1;
        }
        (i > start).then(|| chars[start..i].iter().collect())
    };
    let mut attrs = Vec::new();
    while i < chars.len() {
        if chars[i] != '[' {
            return Err(format!("unexpected `{}` in selector `{text}`", chars[i]));
        }
        i += 1;
        let skip_ws = |i: &mut usize| {
            while *i < chars.len() && chars[*i].is_whitespace() {
                *i += 1;
            }
        };
        skip_ws(&mut i);
        let start = i;
        if chars.get(i) == Some(&'[') {
            // A property binding name: `[checked]`, `[(ngModel)]`, `[attr.x]`.
            i += 1;
            while i < chars.len() && is_attr_name_char(chars[i]) {
                i += 1;
            }
            if chars.get(i) != Some(&']') {
                return Err(format!("expected `]` after a binding name in `{text}`"));
            }
            i += 1;
        } else {
            while i < chars.len() && is_attr_name_char(chars[i]) {
                i += 1;
            }
        }
        let name: String = chars[start..i].iter().collect();
        if name.is_empty() {
            return Err(format!("missing attribute name in `{text}`"));
        }
        skip_ws(&mut i);
        let mut value = None;
        if chars.get(i) == Some(&'=') {
            i += 1;
            skip_ws(&mut i);
            let v: String = match chars.get(i) {
                Some(&q @ ('"' | '\'')) => {
                    let start = i + 1;
                    let end = chars[start..]
                        .iter()
                        .position(|&c| c == q)
                        .ok_or_else(|| format!("unclosed quote in `{text}`"))?;
                    i = start + end + 1;
                    chars[start..start + end].iter().collect()
                }
                _ => {
                    let start = i;
                    while i < chars.len() && !chars[i].is_whitespace() && chars[i] != ']' {
                        i += 1;
                    }
                    chars[start..i].iter().collect()
                }
            };
            if v.is_empty() {
                return Err(format!("missing value after `=` in `{text}`"));
            }
            value = Some(v);
            skip_ws(&mut i);
        }
        let mut ignore_case = CASE_INSENSITIVE_ATTRS
            .iter()
            .any(|a| a.eq_ignore_ascii_case(&name));
        if let Some(&flag @ ('i' | 's' | 'I' | 'S')) = chars.get(i)
            && value.is_some()
        {
            ignore_case = flag.eq_ignore_ascii_case(&'i');
            i += 1;
            skip_ws(&mut i);
        }
        if chars.get(i) != Some(&']') {
            return Err(format!("expected `]` in `{text}`"));
        }
        i += 1;
        attrs.push(AttrTest {
            name,
            value,
            ignore_case,
        });
    }
    if element.is_none() && attrs.is_empty() && chars.first() != Some(&'*') {
        return Err(format!("empty selector `{text}`"));
    }
    Ok(Selector {
        text: text.to_string(),
        element,
        attrs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use duxit_parsers::template;

    fn matching(check: &str, html: &str) -> Vec<String> {
        let check = Check::parse(check).unwrap();
        let Pattern::TemplateElement(sels) = &check.patterns[0];
        template::parse(html)
            .elements
            .iter()
            .filter(|e| sels.iter().any(|s| s.matches(e)))
            .map(|e| html[e.span.start..e.span.end].to_string())
            .collect()
    }

    #[test]
    fn matches_element_and_attribute_value() {
        let html = "<input type=\"checkbox\"><input type=\"text\"><INPUT TYPE=\"Radio\">\
                    <app-x type=\"checkbox\"></app-x><input [type]=\"t\">";
        assert_eq!(
            matching(
                "template.element: input[type=checkbox], input[type=radio]",
                html
            ),
            ["<input type=\"checkbox\">", "<INPUT TYPE=\"Radio\">"]
        );
        assert_eq!(
            matching("template.element: *[type=checkbox]", html).len(),
            2
        );
        assert_eq!(matching("template.element: input[type]", html).len(), 3);
        assert_eq!(
            matching("template.element: input[[type]]", html),
            ["<input [type]=\"t\">"]
        );
        assert_eq!(
            matching(
                "template.element: [[(ngModel)]], [[attr.aria-label]=x]",
                "<a [(ngModel)]=\"v\"></a><b [attr.aria-label]=\"x\"></b><c></c>"
            )
            .len(),
            2
        );
    }

    #[test]
    fn case_flags_and_quotes() {
        let html = "<div role=\"Menu\"></div><div role=\"menu\"></div><a title='a, b'></a>";
        assert_eq!(matching("template.element: div[role=menu]", html).len(), 1);
        assert_eq!(
            matching("template.element: div[role=menu i]", html).len(),
            2
        );
        assert_eq!(
            matching("template.element: div[role=\"menu\"]", html).len(),
            1
        );
        assert_eq!(matching("template.element: a[title='a, b']", html).len(), 1);
        assert_eq!(
            matching(
                "template.element: [(click)]",
                "<b (click)=\"x()\"></b><i></i>"
            )
            .len(),
            1
        );
    }

    #[test]
    fn rejects_bad_checks() {
        for (check, want) in [
            ("", "no pattern"),
            ("template.element input", "expected `<target>: <pattern>`"),
            ("ts.call: foo", "unknown target `ts.call`"),
            ("template.element: input[", "missing attribute name"),
            ("template.element: input[type=]", "missing value"),
            ("template.element: input[type", "expected `]`"),
            ("template.element: input, ", "empty selector"),
            ("template.element: input > b", "unexpected"),
            (
                "template.element: input[[type",
                "expected `]` after a binding name",
            ),
        ] {
            let err = Check::parse(check).unwrap_err().0;
            assert!(err.contains(want), "{check:?}: {err}");
        }
    }
}
