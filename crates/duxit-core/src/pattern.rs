//! The pattern engine (v1): the `check` block of a rule.
//!
//! A check block has one line per pattern: `<target>: <pattern>`.
//!
//! ```text
//! template.element: input[type=checkbox], input[type=radio]
//! ts.import: @angular/animations, @angular/router
//! ts.call: *.join(", ")
//! builtin: no-px
//! ```
//!
//! - `template.element`: elements in `.html` files and inline templates.
//! - `ts.import`: module specifiers of `import`, `export ... from` and
//!   `import()` in TypeScript and JavaScript files. A specifier matches itself and its subpaths
//!   (`@angular/router` matches `@angular/router/testing`).
//! - `ts.call`: one call per line: `name(args)` or `*.name(args)` (a method
//!   call on anything). Each argument is a string literal that must match
//!   the call's argument at that place, or `*` for any argument; more
//!   arguments in the call are allowed. It checks TypeScript and JavaScript code and the
//!   expressions in templates (`{{ }}`, bindings, block conditions).
//! - `builtin`: a check written in Rust (see [`crate::checks`]), for rules
//!   that are not a pattern. It reads the rule's options.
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
    /// `ts.import: <specifier>, ...`
    Import(Vec<String>),
    /// `ts.call: <call>`
    Call(CallPattern),
    /// `builtin: <name>`
    Builtin(String),
    /// `js: <function>`: a function in the rule file's ` ```js ` block.
    Js(String),
}

/// `ts.call: *.join(", ")`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallPattern {
    /// As written, for messages.
    pub text: String,
    pub name: String,
    pub member: bool,
    /// `None`: any argument.
    pub args: Vec<Option<String>>,
}

impl CallPattern {
    fn parse(text: &str) -> std::result::Result<Self, String> {
        let text = text.trim();
        let (member, rest) = match text.strip_prefix("*.") {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        // `*` arguments become an identifier, so oxc reads them as "not a string".
        let code = format!("{}{}", if member { "_." } else { "" }, any_args(rest));
        let module = duxit_parsers::typescript::module(&code);
        let bad = || format!("expected `name(args)` or `*.name(args)`, found `{text}`");
        if module.syntax_error.is_some() || module.calls.len() != 1 {
            return Err(bad());
        }
        let call = &module.calls[0];
        if call.span.start != 0 || call.span.end != code.trim_end_matches(';').len() {
            return Err(bad());
        }
        let open = rest.find('(').ok_or_else(bad)?;
        // `console.log(*)` would match no call: only `*.log(*)` can.
        if rest[..open].trim() != call.name {
            return Err(format!(
                "`{text}`: name a function (`log(...)`) or any method (`*.log(...)`), not an object"
            ));
        }
        // oxc reads every non-string argument as "any": only `*` may mean that.
        let inner = &rest[open + 1..rest.rfind(')').ok_or_else(bad)?];
        let written: Vec<&str> = if inner.trim().is_empty() {
            Vec::new()
        } else {
            split_top_level_commas(inner)
                .into_iter()
                .map(str::trim)
                .collect()
        };
        if written.len() != call.args.len() {
            return Err(bad());
        }
        if let Some((arg, _)) = written
            .iter()
            .zip(&call.args)
            .find(|(w, v)| v.is_none() && **w != "*")
        {
            return Err(format!(
                "`{text}`: argument `{arg}` must be a string literal or `*`"
            ));
        }
        Ok(Self {
            text: text.to_string(),
            name: call.name.clone(),
            member,
            args: call.args.clone(),
        })
    }

    pub fn matches(&self, call: &duxit_parsers::typescript::Call) -> bool {
        call.name == self.name
            && call.member == self.member
            && call.args.len() >= self.args.len()
            && self
                .args
                .iter()
                .zip(&call.args)
                .all(|(want, got)| want.is_none() || want == got)
    }
}

/// `*` outside string literals → `_`, so oxc reads "any argument" as a
/// name, not a string.
fn any_args(code: &str) -> String {
    let mut quote = None;
    code.chars()
        .map(|c| match (quote, c) {
            (None, '"' | '\'' | '`') => {
                quote = Some(c);
                c
            }
            (Some(q), c) if c == q => {
                quote = None;
                c
            }
            (None, '*') => '_',
            _ => c,
        })
        .collect()
}

/// A specifier matches itself and its subpaths.
pub fn import_matches(spec: &str, source: &str) -> bool {
    source
        .strip_prefix(spec)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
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
    pub ignore_case: Option<bool>,
}

/// Targets the engine knows, for error messages.
pub const TARGETS: &[&str] = &["template.element", "ts.import", "ts.call", "builtin", "js"];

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
                "ts.import" => {
                    let specs: Vec<String> = rest
                        .split(',')
                        .map(|s| s.trim().trim_matches(['"', '\'']).to_string())
                        .collect();
                    if specs.iter().any(String::is_empty) {
                        return Err(at(format!("empty module specifier in `{}`", rest.trim())));
                    }
                    patterns.push(Pattern::Import(specs));
                }
                "ts.call" => patterns.push(Pattern::Call(CallPattern::parse(rest).map_err(at)?)),
                "builtin" => {
                    let name = rest.trim();
                    if !crate::checks::NAMES.contains(&name)
                        && !name.strip_prefix("unslop/").is_some_and(|id| {
                            crate::plugins::RULES.iter().any(|(plugin, file, _)| {
                                *plugin == "@duxit/unslop" && file.strip_suffix(".md") == Some(id)
                            })
                        })
                    {
                        return Err(at(format!(
                            "unknown builtin `{name}` (known: {})",
                            crate::checks::NAMES.join(", ")
                        )));
                    }
                    patterns.push(Pattern::Builtin(name.to_string()));
                }
                "js" => {
                    let name = rest.trim();
                    let ident = name.chars().enumerate().all(|(i, c)| {
                        c == '_'
                            || c == '$'
                            || c.is_ascii_alphabetic()
                            || (i > 0 && c.is_ascii_digit())
                    });
                    if name.is_empty() || !ident {
                        return Err(at(format!(
                            "`js:` needs the name of a function in the ```js block, found `{name}`"
                        )));
                    }
                    patterns.push(Pattern::Js(name.to_string()));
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
            && !el.name_matches(&el.name, name)
        {
            return false;
        }
        let component = el.names != duxit_parsers::template::Names::Html
            && (el.name.starts_with(char::is_uppercase) || el.name.contains('.'));
        self.attrs.iter().all(|t| {
            let ignore_case = t.ignore_case.unwrap_or_else(|| {
                !component
                    && CASE_INSENSITIVE_ATTRS
                        .iter()
                        .any(|a| a.eq_ignore_ascii_case(&t.name))
            });
            el.attrs.iter().any(|a| {
                el.name_matches(&a.name, &t.name)
                    && match (&t.value, &a.value) {
                        (None, _) => true,
                        (Some(want), Some(got)) if ignore_case => want.eq_ignore_ascii_case(got),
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
        let mut ignore_case = None;
        if let Some(&flag @ ('i' | 's' | 'I' | 'S')) = chars.get(i)
            && value.is_some()
        {
            ignore_case = Some(flag.eq_ignore_ascii_case(&'i'));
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
        let Pattern::TemplateElement(sels) = &check.patterns[0] else {
            panic!()
        };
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
    fn calls_and_imports() {
        let Check { patterns } =
            Check::parse("ts.call: *.join(\", \")\nts.call: f(*, 'b')\nts.import: a/b, 'c'")
                .unwrap();
        let Pattern::Call(join) = &patterns[0] else {
            panic!()
        };
        assert_eq!((join.name.as_str(), join.member), ("join", true));
        assert_eq!(join.args, [Some(", ".to_string())]);
        let Pattern::Call(f) = &patterns[1] else {
            panic!()
        };
        assert_eq!((f.name.as_str(), f.member), ("f", false));
        assert_eq!(f.args, [None, Some("b".to_string())]);
        let star_check = Check::parse("ts.call: f(\"*\")").unwrap();
        let Pattern::Call(star) = &star_check.patterns[0] else {
            panic!()
        };
        assert_eq!(star.args, [Some("*".to_string())]);
        assert_eq!(patterns[2], Pattern::Import(vec!["a/b".into(), "c".into()]));
        let m = duxit_parsers::typescript::module(
            "x.join(', ', 1); join(', '); f(1, 'b', 2); f(1, 'c');",
        );
        let hits: Vec<_> = m
            .calls
            .iter()
            .map(|c| (join.matches(c), f.matches(c)))
            .collect();
        assert_eq!(
            hits,
            [(true, false), (false, false), (false, true), (false, false)]
        );
        assert!(import_matches("a/b", "a/b") && import_matches("a/b", "a/b/c"));
        assert!(!import_matches("a/b", "a/bc") && !import_matches("a/b", "a"));
        for bad in [
            "ts.call: console.log(*)",
            "ts.call: *.a.b(*)",
            "ts.call: f(42)",
            "ts.call: f(*, 0)",
            "ts.call: f(x)",
            "ts.call: join",
            "ts.call: a(); b()",
            "ts.call: x.y.z(1",
            "ts.import: a,,b",
            "builtin: nope",
        ] {
            assert!(Check::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn rejects_bad_checks() {
        for (check, want) in [
            ("", "no pattern"),
            ("template.element input", "expected `<target>: <pattern>`"),
            ("css.rule: foo", "unknown target `css.rule`"),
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
