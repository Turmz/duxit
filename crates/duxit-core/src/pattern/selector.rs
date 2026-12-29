//! Evaluate selector chains as sets of elements, without recursive tree walks.
use duxit_parsers::template::{Element, Names};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selector {
    pub text: String,
    steps: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Step {
    axis: Axis,
    tag: Option<String>,
    tests: Vec<Test>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Axis {
    Descendant,
    Child,
    Adjacent,
    Sibling,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Test {
    Attr(AttrTest),
    Class(String),
    Id(String),
    Empty,
    First,
    Not(Vec<Selector>),
    Has(Vec<Selector>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct AttrTest {
    name: String,
    op: char,
    value: Option<String>,
    ignore_case: Option<bool>,
}

pub(crate) struct Tree<'a> {
    nodes: &'a [Element],
    pub parents: Vec<Option<usize>>,
    previous: Vec<Option<usize>>,
}

impl<'a> Tree<'a> {
    pub fn new(nodes: &'a [Element]) -> Self {
        let mut positions = HashMap::new();
        let mut last = HashMap::new();
        let mut parents = Vec::new();
        let mut previous = Vec::new();
        for (i, el) in nodes.iter().enumerate() {
            let parent = el.parent_start.and_then(|s| positions.get(&s).copied());
            parents.push(parent);
            previous.push(last.insert((parent, el.jsx_group), i));
            positions.insert(el.span.start, i);
        }
        Self {
            nodes,
            parents,
            previous,
        }
    }

    // Follow one combinator. For :has, propagate matches back to their
    // anchors. Parents and preceding siblings always precede the node.
    fn related(&self, mut hits: Vec<bool>, axis: Axis, reverse: bool) -> Vec<bool> {
        let links = match axis {
            Axis::Descendant | Axis::Child => &self.parents,
            Axis::Adjacent | Axis::Sibling => &self.previous,
        };
        let transitive = matches!(axis, Axis::Descendant | Axis::Sibling);
        let mut out = vec![false; hits.len()];
        if reverse {
            for i in (0..hits.len()).rev() {
                if hits[i]
                    && let Some(j) = links[i]
                {
                    out[j] = true;
                    if transitive {
                        hits[j] = true;
                    }
                }
            }
        } else {
            for (i, link) in links.iter().enumerate() {
                if let Some(j) = *link {
                    out[i] = hits[j] || (transitive && out[j]);
                }
            }
        }
        out
    }

    fn filter(&self, step: &Step, hits: &mut [bool]) {
        if let Some(tag) = &step.tag {
            for (hit, el) in hits.iter_mut().zip(self.nodes) {
                *hit &= el.name_matches(&el.name, tag);
            }
        }
        for test in &step.tests {
            if let Test::Has(list) | Test::Not(list) = test {
                let relative = matches!(test, Test::Has(_));
                let mut found = vec![false; hits.len()];
                for sel in list {
                    for (matched, value) in found.iter_mut().zip(self.select(sel, relative)) {
                        *matched |= value;
                    }
                }
                for (hit, value) in hits.iter_mut().zip(found) {
                    *hit &= value == relative;
                }
                continue;
            }
            for (i, (hit, el)) in hits.iter_mut().zip(self.nodes).enumerate() {
                *hit = *hit
                    && match test {
                        Test::Attr(t) => t.matches(el),
                        Test::Class(class) => el
                            .attr("class")
                            .or_else(|| {
                                (el.names == Names::Exact)
                                    .then(|| el.attr("className"))
                                    .flatten()
                            })
                            .and_then(|a| a.value.as_ref())
                            .is_some_and(|s| s.split_ascii_whitespace().any(|c| c == class)),
                        Test::Id(id) => el.attr("id").and_then(|a| a.value.as_ref()) == Some(id),
                        Test::Empty => el.empty,
                        Test::First => self.previous[i].is_none(),
                        _ => unreachable!(),
                    }
            }
        }
    }

    pub fn select(&self, selector: &Selector, relative: bool) -> Vec<bool> {
        let mut hits = vec![true; self.nodes.len()];
        if relative {
            for step in selector.steps.iter().rev() {
                self.filter(step, &mut hits);
                hits = self.related(hits, step.axis, true);
            }
        } else {
            for (i, step) in selector.steps.iter().enumerate() {
                if i > 0 {
                    hits = self.related(hits, step.axis, false);
                }
                self.filter(step, &mut hits);
            }
        }
        hits
    }
}

impl AttrTest {
    fn matches(&self, el: &Element) -> bool {
        let component = el.names != Names::Html
            && (el.name.starts_with(char::is_uppercase) || el.name.contains('.'));
        let insensitive = self.ignore_case.unwrap_or_else(|| {
            !component
                && CASE_INSENSITIVE_ATTRS
                    .iter()
                    .any(|a| a.eq_ignore_ascii_case(&self.name))
        });
        el.attrs.iter().any(|a| {
            if !el.name_matches(&a.name, &self.name) {
                return false;
            }
            let Some(want) = &self.value else { return true };
            let Some(got) = &a.value else { return false };
            let compare = |got: &str, want: &str| match self.op {
                '*' => got.contains(want),
                '~' => got.split_ascii_whitespace().any(|v| v == want),
                '^' => got.starts_with(want),
                '$' => got.ends_with(want),
                _ => got == want,
            };
            if insensitive {
                compare(&got.to_ascii_lowercase(), &want.to_ascii_lowercase())
            } else {
                compare(got, want)
            }
        })
    }
}

pub(super) fn parse(text: &str) -> Result<Vec<Selector>, String> {
    let mut p = Parser {
        chars: text.chars().collect(),
        i: 0,
    };
    let list = p.list(0, false)?;
    if let Some(c) = p.peek() {
        return Err(format!("unexpected `{c}` in selector `{text}`"));
    }
    Ok(list)
}

struct Parser {
    chars: Vec<char>,
    i: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.i).copied()
    }
    fn take(&mut self, c: char) -> bool {
        if self.peek() != Some(c) {
            return false;
        }
        self.i += 1;
        true
    }
    fn spaces(&mut self) -> bool {
        let start = self.i;
        while self.peek().is_some_and(char::is_whitespace) {
            self.i += 1;
        }
        self.i != start
    }
    fn ident(&mut self) -> Result<String, String> {
        let start = self.i;
        while self
            .peek()
            .is_some_and(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
        {
            self.i += 1;
        }
        if self.i == start {
            return Err("expected selector name".into());
        }
        Ok(self.chars[start..self.i].iter().collect())
    }

    fn list(&mut self, depth: usize, relative: bool) -> Result<Vec<Selector>, String> {
        if depth > 16 {
            return Err("selector nesting exceeds 16 levels".into());
        }
        let mut list = Vec::new();
        loop {
            self.spaces();
            let start = self.i;
            let mut steps = Vec::new();
            loop {
                let axis = if relative || !steps.is_empty() {
                    let axis = if self.take('>') {
                        Axis::Child
                    } else if self.take('+') {
                        Axis::Adjacent
                    } else if self.take('~') {
                        Axis::Sibling
                    } else {
                        Axis::Descendant
                    };
                    self.spaces();
                    axis
                } else {
                    Axis::Descendant
                };
                let begin = self.i;
                let tag = if self.take('*')
                    || matches!(self.peek(), None | Some('.' | '#' | ':' | '[' | ',' | ')'))
                {
                    None
                } else {
                    let mut tag = self.ident()?;
                    while self.take('\\') {
                        if !self.take('.') {
                            return Err("only a dot can be escaped in a tag name".into());
                        }
                        tag.push('.');
                        tag.push_str(&self.ident()?);
                    }
                    Some(tag)
                };
                let mut tests = Vec::new();
                loop {
                    let t = if self.take('.') {
                        Test::Class(self.ident()?)
                    } else if self.take('#') {
                        Test::Id(self.ident()?)
                    } else if self.peek() == Some('[') {
                        Test::Attr(self.attribute()?)
                    } else if self.take(':') {
                        let name = self.ident()?.to_ascii_lowercase();
                        match name.as_str() {
                            "first-child" => Test::First,
                            "empty" => Test::Empty,
                            "not" | "has" => {
                                if !self.take('(') {
                                    return Err(format!("expected `(` after :{name}"));
                                }
                                let nested = self.list(depth + 1, name == "has")?;
                                if !self.take(')') {
                                    return Err(format!("missing `)` after :{name}"));
                                }
                                if name == "has" {
                                    Test::Has(nested)
                                } else {
                                    Test::Not(nested)
                                }
                            }
                            _ => return Err(format!("unsupported pseudo-class `:{name}`")),
                        }
                    } else {
                        break;
                    };
                    tests.push(t);
                }
                if self.i == begin {
                    return Err("empty selector".into());
                }
                steps.push(Step { axis, tag, tests });
                let spaced = self.spaces();
                match self.peek() {
                    None | Some(',' | ')') => break,
                    Some('>' | '+' | '~') => (),
                    Some(_) if spaced => (),
                    Some(c) => return Err(format!("unexpected `{c}` in selector")),
                }
            }
            list.push(Selector {
                text: self.chars[start..self.i]
                    .iter()
                    .collect::<String>()
                    .trim()
                    .into(),
                steps,
            });
            if !self.take(',') {
                return Ok(list);
            }
        }
    }
    fn attribute(&mut self) -> Result<AttrTest, String> {
        self.i += 1;
        self.spaces();
        let start = self.i;
        // A property binding name has its own pair of brackets.
        let binding = self.take('[');
        let inner = self.i;
        while let Some(c) = self.peek() {
            if !is_attr_name_char(c) || (c == '*' && self.i != inner) {
                break;
            }
            self.i += 1;
        }
        if self.i == inner {
            return Err("missing attribute name".into());
        }
        if binding && !self.take(']') {
            return Err("expected `]` after a binding name".into());
        }
        let name = self.chars[start..self.i].iter().collect();
        self.spaces();
        let mut op = '=';
        let mut value = None;
        let mut ignore_case = None;
        if let Some(c @ ('*' | '~' | '^' | '$')) = self.peek() {
            op = c;
            self.i += 1;
        }
        if self.take('=') {
            self.spaces();
            let mut v = String::new();
            if let Some(q @ ('"' | '\'')) = self.peek() {
                self.i += 1;
                while !self.take(q) {
                    self.take('\\');
                    v.push(self.peek().ok_or("unclosed quote in attribute selector")?);
                    self.i += 1;
                }
            } else {
                while let Some(c) = self.peek() {
                    if c.is_whitespace() || c == ']' {
                        break;
                    }
                    if matches!(c, '=' | '[' | '"' | '\'' | '\\') {
                        return Err("quote the attribute value".into());
                    }
                    v.push(c);
                    self.i += 1;
                }
                if v.is_empty() {
                    return Err("missing value after `=`".into());
                }
            }
            if v.is_empty() && op != '=' {
                return Err("empty attribute operand".into());
            }
            value = Some(v);
            if self.spaces()
                && let Some(flag @ ('i' | 's' | 'I' | 'S')) = self.peek()
            {
                self.i += 1;
                ignore_case = Some(flag.eq_ignore_ascii_case(&'i'));
                self.spaces();
            }
        } else if op != '=' {
            return Err(format!("expected `=` after `{op}`"));
        }
        if !self.take(']') {
            return Err("expected `]` in attribute selector".into());
        }
        Ok(AttrTest {
            name,
            op,
            value,
            ignore_case,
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
