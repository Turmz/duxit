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
//! See docs/patterns.md for the grammar, matching rules and examples.

use crate::{Error, Result};
mod selector;
pub use selector::Selector;
pub(crate) use selector::Tree;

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
    Import(Vec<ImportPattern>),
    Template(String),
    Member(String),
    AtRule(String),
    Declaration(String),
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
    constructor: bool,
    receiver: Option<String>,
    identifiers: Vec<Option<String>>,
    /// Static strings. A missing string is either an identifier or a wildcard.
    pub args: Vec<Option<String>>,
}

impl CallPattern {
    fn parse(text: &str) -> std::result::Result<Self, String> {
        let text = text.trim();
        let bad = || format!("expected a function, method or constructor call, found `{text}`");
        let text = text.strip_suffix(';').unwrap_or(text).trim();
        let open = text.find('(').ok_or_else(bad)?;
        let target = text[..open].trim();
        let constructor = target.starts_with("new ");
        let target = target.strip_prefix("new ").unwrap_or(target).trim();
        let (receiver, name) = target
            .rsplit_once('.')
            .map_or((None, target), |(obj, name)| (Some(obj), name));
        if !identifier(name)
            || receiver.is_some_and(|obj| obj != "*" && !obj.split('.').all(identifier))
        {
            return Err(bad());
        }
        let code = any_args(text);
        let module = duxit_parsers::typescript::module(&code);
        let [call] = module.calls.as_slice() else {
            return Err(bad());
        };
        if module.syntax_error.is_some()
            || call.span.start != 0
            || call.span.end != code.len()
            || call.name != name
            || call.constructor != constructor
            || !text.ends_with(')')
        {
            return Err(bad());
        }
        let inner = &text[open + 1..text.len() - 1];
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
        let mut identifiers = Vec::new();
        for (i, arg) in written.iter().enumerate() {
            if *arg == "*" || call.args[i].is_some() {
                identifiers.push(None);
            } else if call.identifiers[i].as_deref() == Some(*arg) {
                identifiers.push(Some(arg.to_string()));
            } else {
                return Err(format!("unsupported argument `{arg}` in `{text}`"));
            }
        }
        Ok(Self {
            text: text.to_string(),
            name: call.name.clone(),
            member: receiver.is_some(),
            receiver: receiver.filter(|r| *r != "*").map(str::to_string),
            constructor,
            identifiers,
            args: call.args.clone(),
        })
    }

    pub fn matches(&self, call: &duxit_parsers::typescript::Call) -> bool {
        call.name == self.name
            && call.member == self.member
            && call.constructor == self.constructor
            && (self.receiver.is_none() || self.receiver == call.receiver)
            && call.args.len() >= self.args.len()
            && self.args.iter().enumerate().all(|(i, want)| {
                if let Some(value) = want {
                    call.args[i]
                        .as_ref()
                        .is_some_and(|got| wildcard(value, got))
                } else {
                    self.identifiers[i].is_none() || self.identifiers[i] == call.identifiers[i]
                }
            })
    }
}

fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.chars().enumerate().all(|(i, c)| {
            c == '_' || c == '$' || c.is_alphabetic() || (i > 0 && c.is_ascii_digit())
        })
}

pub(crate) fn css_matches(pattern: &str, text: &str) -> bool {
    fn normalize(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        let mut quote = None;
        let mut space = false;
        let mut chars = s.chars();
        while let Some(c) = chars.next() {
            if quote.is_none() {
                if c.is_ascii_whitespace() {
                    space = true;
                    continue;
                }
                if space && !out.is_empty() && !out.ends_with([':', '(']) && !matches!(c, ':' | ')')
                {
                    out.push(' ');
                }
                space = false;
                if matches!(c, '\'' | '"') {
                    quote = Some(c);
                }
            } else if quote == Some(c) {
                quote = None;
            }
            out.push(c);
            if c == '\\'
                && let Some(escaped) = chars.next()
            {
                out.push(escaped);
            }
        }
        out
    }
    wildcard(&normalize(pattern), &normalize(text))
}

/// Only stars have special meaning. In particular '?' in a URL is literal.
pub(crate) fn wildcard(pattern: &str, value: &str) -> bool {
    let Some((prefix, rest)) = pattern.split_once('*') else {
        return pattern == value;
    };
    let (middle, suffix) = rest.rsplit_once('*').unwrap_or(("", rest));
    let Some(mut tail) = value
        .strip_prefix(prefix)
        .and_then(|v| v.strip_suffix(suffix))
    else {
        return false;
    };
    for part in middle.split('*') {
        let Some((_, rest)) = tail.split_once(part) else {
            return false;
        };
        tail = rest;
    }
    true
}

#[derive(Debug, Clone)]
pub struct ImportPattern {
    pub source: String,
    names: Vec<String>,
    glob: Option<globset::GlobMatcher>,
}
impl PartialEq for ImportPattern {
    fn eq(&self, other: &Self) -> bool {
        self.source == other.source && self.names == other.names
    }
}
impl Eq for ImportPattern {}

impl ImportPattern {
    fn parse(text: &str) -> std::result::Result<Vec<Self>, String> {
        let (names, specs) = if let Some((names, source)) = text.trim().split_once(" from ") {
            let names = names
                .trim()
                .strip_prefix('{')
                .and_then(|s| s.strip_suffix('}'))
                .ok_or("expected `{ Name } from package`")?;
            let names: Vec<_> = names.split(',').map(|s| s.trim().to_owned()).collect();
            if !names.iter().all(|s| identifier(s)) {
                return Err("invalid named import".into());
            }
            (names, source)
        } else {
            (Vec::new(), text)
        };
        specs
            .split(',')
            .map(|s| {
                let s = s.trim();
                let s = if s.starts_with(['\'', '"']) {
                    s[1..]
                        .strip_suffix(s.chars().next().unwrap())
                        .ok_or("unclosed module specifier")?
                } else {
                    s
                };
                if s.is_empty()
                    || s.contains(['\'', '"'])
                    || (s.contains('*') && s.contains(['{', '}', '[', ']', '?']))
                    || s.starts_with('{')
                    || s.contains(char::is_whitespace)
                {
                    return Err(format!("invalid module specifier `{s}`"));
                }
                let glob = if s.contains('*') {
                    Some(
                        globset::GlobBuilder::new(s)
                            .literal_separator(true)
                            .build()
                            .map_err(|e| e.to_string())?
                            .compile_matcher(),
                    )
                } else {
                    None
                };
                Ok(Self {
                    source: s.into(),
                    names: names.clone(),
                    glob,
                })
            })
            .collect()
    }
    pub fn matches(&self, i: &duxit_parsers::typescript::Import) -> bool {
        self.names.iter().all(|n| i.names.contains(n))
            && self.glob.as_ref().map_or_else(
                || import_matches(&self.source, &i.source),
                |g| g.is_match(&i.source),
            )
    }
}

/// `*` outside string literals → `_`, so oxc reads "any argument" as a
/// name, not a string.
fn any_args(code: &str) -> String {
    let mut quote = None;
    let mut escaped = false;
    code.chars()
        .map(|c| match (quote, c) {
            (Some(_), _) if escaped => {
                escaped = false;
                c
            }
            (Some(_), '\\') => {
                escaped = true;
                c
            }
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

/// Targets the engine knows, for error messages.
pub const TARGETS: &[&str] = &[
    "template.element",
    "ts.import",
    "ts.call",
    "ts.template",
    "ts.member",
    "scss.atrule",
    "scss.declaration",
    "css.atrule",
    "css.declaration",
    "builtin",
    "js",
];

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
                    patterns.push(Pattern::TemplateElement(selector::parse(rest).map_err(at)?));
                }
                "ts.import" => {
                    patterns.push(Pattern::Import(ImportPattern::parse(rest).map_err(at)?))
                }
                "ts.member" => {
                    let name = rest.trim();
                    if !name.split('.').all(identifier) {
                        return Err(at(format!("expected a member name, found `{name}`")));
                    }
                    patterns.push(Pattern::Member(name.into()));
                }
                "ts.template" => {
                    let text = rest.trim();
                    let body = if let Some(inner) = text.strip_prefix('`') {
                        inner
                            .strip_suffix('`')
                            .ok_or_else(|| at("unclosed template literal".into()))?
                    } else {
                        text
                    };
                    if body.is_empty() {
                        return Err(at("expected a template pattern".into()));
                    }
                    patterns.push(Pattern::Template(body.into()));
                }
                "scss.atrule" | "css.atrule" => {
                    let header = rest.trim().trim_end_matches(';').trim();
                    if !header.starts_with('@') || header.len() < 2 || header.contains(['{', '}']) {
                        return Err(at(
                            "expected an at-rule header like `@media (max-width: *)`".into(),
                        ));
                    }
                    patterns.push(Pattern::AtRule(header.into()));
                }
                "scss.declaration" | "css.declaration" => {
                    let declaration = rest.trim().trim_end_matches(';').trim();
                    if !declaration.split_once(':').is_some_and(|(key, value)| {
                        !key.trim().is_empty() && !value.trim().is_empty()
                    }) {
                        return Err(at("expected a CSS declaration like `color: *`".into()));
                    }
                    patterns.push(Pattern::Declaration(declaration.into()));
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

fn split_top_level_commas(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut depth, mut quote, mut start) = (0usize, None, 0);
    let mut escaped = false;
    for (i, c) in text.char_indices() {
        match (quote, c) {
            (Some(_), _) if escaped => escaped = false,
            (Some(_), '\\') => escaped = true,
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'' | '`') => quote = Some(c),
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

#[cfg(test)]
mod tests {
    use super::*;
    use duxit_parsers::template;

    fn matching(check: &str, html: &str) -> Vec<String> {
        let check = Check::parse(check).unwrap();
        let Pattern::TemplateElement(sels) = &check.patterns[0] else {
            panic!()
        };
        let t = template::parse(html);
        let tree = Tree::new(&t.elements);
        t.elements
            .iter()
            .enumerate()
            .filter(|(i, _)| sels.iter().any(|s| tree.select(s, false)[*i]))
            .map(|(_, e)| html[e.span.start..e.span.end].to_string())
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
        assert_eq!(
            patterns[2],
            Pattern::Import(ImportPattern::parse("a/b,c").unwrap())
        );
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
            "ts.call: *.a.b(*)",
            "ts.call: f(42)",
            "ts.call: f(*, 0)",
            "ts.call: join",
            "ts.call: a(); b()",
            "ts.call: x.y.z(1",
            "ts.import: a,,b",
            "builtin: nope",
            "template.element: input:disabled",
            "template.element: p::after",
            "template.element: input[attr|=value]",
            "template.element: div:not()",
            "template.element: p:has(> )",
            "template.element: a >",
            "template.element: .",
            "template.element: div[data==x]",
            "ts.member: foo()",
            "ts.template:",
            "ts.import: { bad as alias } from module",
            "scss.declaration: color",
            "scss.atrule: media",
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
            ("template.element: input:hover", "unsupported pseudo-class"),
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
