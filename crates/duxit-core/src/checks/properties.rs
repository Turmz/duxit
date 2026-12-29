//! The CSS custom properties a file reads and sets, in any language Duxit parses.

use crate::engine::{FileCtx, Parsed};
use crate::index::{self, Index, SassImport};
use duxit_parsers::{
    PARSER_CRASHED, Span, scss,
    template::Names,
    typescript::{InlineTemplate, Module, PropertyName, cook},
};
use std::collections::BTreeSet;

use super::{Hit, Options, strings};
use serde_json::Value;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Property {
    pub name: String,
    start: usize,
    end: usize,
    /// `name` is only the fixed start of a name built at runtime (`var(--x-${n})`).
    built: bool,
}

impl Property {
    /// `--x`, or `--x-*` for a built name.
    pub fn glob(&self) -> String {
        format!("{}{}", self.name, if self.built { "*" } else { "" })
    }
}

#[derive(Debug, Default)]
pub(crate) struct Properties {
    pub reads: Vec<Property>,
    /// Set outside a stylesheet: `[style.--x]`, `style="--x: 1px"`, `setProperty('--x', y)`.
    pub sets: Vec<Property>,
    /// Defined in a stylesheet or a `<style>` tag.
    pub defines: Vec<String>,
    pub imports: Vec<SassImport>,
    /// The parser crashed on a `<style>` tag or component styles.
    pub crashed: bool,
}

pub(crate) fn collect(
    src: &str,
    templates: &[Parsed],
    module: Option<&Module>,
    sheet: Option<&scss::Stylesheet>,
) -> Properties {
    let mut out = Properties::default();
    if let Some(sheet) = sheet {
        out.sheet(sheet, src, 0, &|offset| offset);
    }
    for p in templates {
        let pos = |offset| p.pos(offset);
        let text = p.inline.as_ref().map_or(src, |t| t.text());
        for el in &p.template.elements {
            for a in &el.attrs {
                let binding = match el.names {
                    Names::Exact => a.name.strip_prefix("style:"),
                    Names::Html => a.name.strip_prefix("[style."),
                    _ => None,
                };
                if let Some(name) = binding
                    && name.starts_with("--")
                {
                    let start = a.span.start + a.name.len() - name.len();
                    // Without a unit: `[style.--x.px]`.
                    let name = name[..ident_len(name)].to_string();
                    out.sets.push(Property {
                        start: pos(start),
                        end: pos(start + name.len()),
                        name,
                        built: false,
                    });
                }
                if let Some(value) = a.value_span {
                    let context = match a.name.as_str() {
                        "style" => Context::Style,
                        "[style]" | "[ngStyle]" | ":style" | "v-bind:style" => Context::BoundStyle,
                        _ => Context::Text,
                    };
                    out.scan(&text[value.start..value.end], context, &|i| {
                        pos(value.start + i)
                    });
                }
            }
            if el.names == Names::Html && el.name.eq_ignore_ascii_case("style") {
                let body = &text[el.span.end..];
                let end = body
                    .as_bytes()
                    .windows(7)
                    .position(|w| w.eq_ignore_ascii_case(b"</style"))
                    .unwrap_or(body.len());
                out.sheet(&scss::stylesheet(&body[..end]), text, el.span.end, &pos);
            }
        }
        for block in p.template.blocks.iter().filter(|b| b.name == "let") {
            out.scan(
                &text[block.span.start..block.span.end],
                Context::Text,
                &|i| pos(block.span.start + i),
            );
        }
    }
    if let Some(module) = module {
        for style in &module.component_styles {
            let css = InlineTemplate::new(src, Span::new(style.start + 1, style.end - 1));
            out.sheet(&scss::stylesheet(css.text()), css.text(), 0, &|i| {
                css.source_offset(i)
            });
        }
        for literal in &module.strings {
            // Inline templates and component styles were parsed above with
            // their own rules for comments, strings and source locations.
            if templates
                .iter()
                .filter_map(|p| p.inline.as_ref())
                .any(|t| literal.start <= t.span.start && literal.end >= t.span.end)
                || module
                    .component_styles
                    .iter()
                    .any(|s| s.start <= literal.start && literal.end <= s.end)
            {
                continue;
            }
            let raw = &src[literal.start..literal.end];
            let context = Context::Script(module.property_names.get(&literal.start).copied());
            if raw.contains('\\') {
                let (text, offsets) = cook(raw, literal.start);
                out.scan(&text, context, &|i| offsets[i]);
            } else {
                out.scan(raw, context, &|i| literal.start + i);
            }
        }
    }
    // A JSX attribute can also be visited as a script literal.
    for list in [&mut out.reads, &mut out.sets] {
        list.sort_by_key(|p| (p.start, p.end));
        list.dedup_by_key(|p| (p.start, p.end));
    }
    out
}

#[derive(Clone, Copy)]
enum Context {
    Style,
    BoundStyle,
    Text,
    Script(Option<PropertyName>),
}

impl Properties {
    fn sheet(
        &mut self,
        sheet: &scss::Stylesheet,
        text: &str,
        base: usize,
        pos: &dyn Fn(usize) -> usize,
    ) {
        self.crashed |= sheet
            .errors
            .iter()
            .any(|e| e.message.contains(PARSER_CRASHED));
        self.defines
            .extend(sheet.defines.iter().map(|d| d.name.clone()));
        self.imports
            .extend(sheet.imports.iter().map(SassImport::from));
        self.reads.extend(sheet.uses.iter().map(|u| {
            // Parsed SCSS includes the interpolation in the name. Raw
            // custom property values give us only the token before it.
            let name = u.name.split("#{").next().unwrap_or_default();
            let start = base + u.span.start;
            Property {
                name: name.to_string(),
                start: pos(start),
                end: pos(start + name.len()),
                built: text[start + name.len()..].starts_with("#{"),
            }
        }));
    }

    /// Advance through each literal once. A static style is CSS, whereas
    /// quotes in a binding can enclose an expression that produces CSS.
    fn scan(&mut self, text: &str, context: Context, pos: &dyn Fn(usize) -> usize) {
        let mut at = 0;
        let mut argument = false;
        while at < text.len() {
            let rest = &text[at..];
            if rest.starts_with("/*") {
                at = skip_trivia(text, at);
                continue;
            }
            if matches!(context, Context::Style) && rest.starts_with(['\'', '"']) {
                let quote = rest.as_bytes()[0];
                at += 1;
                while let Some(&byte) = text.as_bytes().get(at) {
                    at += 1;
                    if byte == quote {
                        break;
                    }
                    if byte == b'\\' && at < text.len() {
                        at += 1;
                    }
                }
                argument = false;
                continue;
            }
            if rest
                .get(..4)
                .is_some_and(|s| s.eq_ignore_ascii_case("var("))
                && !text[..at].ends_with(ident_char)
            {
                at = skip_trivia(text, at + 4);
                argument = true;
                continue;
            }
            let is_var = std::mem::take(&mut argument);
            if !rest.starts_with("--") {
                at += rest.chars().next().unwrap().len_utf8();
                continue;
            }
            let start = at;
            at += ident_len(rest);
            if at == start + 2 || text[..start].ends_with(ident_char) {
                continue;
            }
            let end = at;
            at = skip_trivia(text, end);
            let after = &text[at..];
            let (list, built) = if is_var {
                (&mut self.reads, !after.starts_with([')', ',']))
            } else if let Context::Script(role) = context {
                if start != 0 || end != text.len() {
                    continue;
                }
                match role {
                    Some(PropertyName::Read { dynamic }) => (&mut self.reads, dynamic),
                    Some(PropertyName::Set { dynamic }) => (&mut self.sets, dynamic),
                    None => continue,
                }
            } else {
                let quote = ['\\', '\'', '"', '`'];
                let before = text[..start].trim_end().trim_end_matches(quote).trim_end();
                let key = after.trim_start_matches(quote).trim_start();
                let built = !after.starts_with(quote) || key.starts_with('+');
                if method(before, "getPropertyValue") {
                    (&mut self.reads, built)
                } else if method(before, "setProperty") && !empty_value(key) {
                    (&mut self.sets, built)
                } else if matches!(context, Context::Style | Context::BoundStyle)
                    && key.starts_with(':')
                    && !before.ends_with('?')
                {
                    (&mut self.sets, false)
                } else {
                    continue;
                }
            };
            list.push(Property {
                name: text[start..end].to_string(),
                start: pos(start),
                end: pos(end),
                built,
            });
        }
    }
}

fn empty_value(key: &str) -> bool {
    let Some(value) = key.strip_prefix(',').map(str::trim_start) else {
        return false;
    };
    ["''", "\"\"", "``"].iter().any(|q| {
        value
            .strip_prefix(q)
            .is_some_and(|s| s.trim_start().starts_with([',', ')']))
    })
}

fn skip_trivia(text: &str, mut at: usize) -> usize {
    loop {
        let rest = text[at..].trim_start();
        let Some(comment) = rest.strip_prefix("/*") else {
            return text.len() - rest.len();
        };
        let Some(end) = comment.find("*/") else {
            return text.len();
        };
        at = text.len() - comment.len() + end + 2;
    }
}

fn method(before: &str, name: &str) -> bool {
    before
        .strip_suffix('(')
        .and_then(|s| s.trim_end().strip_suffix(name))
        .is_some_and(|s| !s.ends_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '$')))
}

fn ident_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '_')
}

fn ident_len(text: &str) -> usize {
    text.find(|c| !ident_char(c)).unwrap_or(text.len())
}

/// A `var(--x)` whose property does not exist. Options: `prefix`, `sources`
/// (files that define properties: stylesheets, or templates that set them) and
/// `readers` (stylesheets: also report a property that is set but never read).
pub(super) fn defined(file: &FileCtx, options: &Options, index: &Index) -> Vec<Hit> {
    let prefix = options
        .get("prefix")
        .and_then(Value::as_str)
        .unwrap_or("--");
    let mut found = collect(file.src, file.templates, file.module, file.sheet);
    for list in [&mut found.reads, &mut found.sets] {
        list.retain(|p| p.name.starts_with(prefix));
    }
    let readers = strings(options, "readers");
    if found.reads.is_empty() && (found.sets.is_empty() || readers.is_empty()) {
        return Vec::new();
    }
    let own = index::Facts {
        defines: found.defines,
        imports: found.imports,
        crashed: found.crashed,
        ..Default::default()
    };
    // Code that Duxit could not read may define any of these.
    let crashed = index.crashed(&file.path, &own);
    if !crashed.is_empty() {
        file.unread.replace(crashed);
        return Vec::new();
    }
    // Resolve declared generated sources before following any Sass imports.
    let sources = index.files(&strings(options, "sources"));
    let mut defined = index.defined_with_imports(&file.path, &own);
    let mut set: BTreeSet<String> = found.sets.iter().map(Property::glob).collect();
    for source in sources {
        // The current buffer may have unsaved edits.
        if source != file.path
            && let Some(f) = index.facts(&source)
        {
            defined.extend(index.defined_with_imports(&source, &f));
            set.extend(f.sets);
        }
    }
    let mut hits = Vec::new();
    if !readers.is_empty() && !found.sets.is_empty() {
        let mut read: BTreeSet<String> = found.reads.iter().map(Property::glob).collect();
        for reader in index
            .files(&readers)
            .into_iter()
            .filter(|p| p != &file.path)
        {
            read.extend(index.facts(&reader).into_iter().flat_map(|f| f.reads));
        }
        for p in &found.sets {
            if !exists(&defined, p, prefix) && !exists(&read, p, prefix) {
                hits.push(Hit::new(
                    p.start,
                    p.end,
                    format!("`{}` is set here, but nothing reads it", p.glob()),
                ));
            }
        }
    }
    defined.extend(set);
    hits.extend(
        found
            .reads
            .iter()
            .filter(|p| !exists(&defined, p, prefix))
            .map(|p| {
                let message = if p.built {
                    format!(
                        "no name that starts with `{}` is defined in the token files",
                        p.name
                    )
                } else {
                    format!("`{}` is not defined in the token files", p.name)
                };
                Hit::new(p.start, p.end, message)
            }),
    );
    hits
}

/// A built name exists if some name could complete it. One without a fixed
/// part of its own (`--op-${n}`) can be anything.
fn exists(names: &BTreeSet<String>, p: &Property, prefix: &str) -> bool {
    index::is_defined(names, &p.name, prefix)
        || (p.built
            && (p.name.len() <= prefix.len() || names.iter().any(|n| n.starts_with(&p.name))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_literal_scans_comments_and_references_in_order() {
        let part = "/* var(--hidden) */ var(/* theme */ --gap /* fixed */, var(--fallback)) ";
        let src = part.repeat(10_000);
        let mut props = Properties::default();
        props.scan(&src, Context::Script(None), &|i| i);
        assert_eq!(props.reads.len(), 20_000);
        for (i, pair) in props.reads.as_chunks::<2>().0.iter().enumerate() {
            for (item, name) in pair.iter().zip(["--gap", "--fallback"]) {
                assert_eq!(item.start, i * part.len() + part.find(name).unwrap());
                assert_eq!(item.name, name);
                assert!(!item.built);
            }
        }
    }
}
