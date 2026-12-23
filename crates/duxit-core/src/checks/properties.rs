//! The CSS custom properties a file reads and sets, in any language Duxit parses.

use crate::engine::{FileCtx, Parsed};
use crate::index::{self, Index, SassImport};
use duxit_parsers::{
    Span, scss,
    template::Names,
    typescript::{InlineTemplate, Module},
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
                if let Some(name) = a.name.strip_prefix("[style.")
                    && name.starts_with("--")
                {
                    let start = a.span.start + "[style.".len();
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
                    out.scan(text, value.start, value.end, &pos);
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
            out.scan(text, block.span.start, block.span.end, &pos);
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
            out.scan(src, literal.start, literal.end, &|offset| offset);
        }
    }
    // A JSX attribute can also be visited as a script literal.
    for list in [&mut out.reads, &mut out.sets] {
        list.sort_by_key(|p| (p.start, p.end));
        list.dedup_by_key(|p| (p.start, p.end));
    }
    out
}

impl Properties {
    fn sheet(
        &mut self,
        sheet: &scss::Stylesheet,
        text: &str,
        base: usize,
        pos: &dyn Fn(usize) -> usize,
    ) {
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

    /// Find `--x` names in `text[from..to]`, a string in some host language.
    fn scan(&mut self, text: &str, from: usize, to: usize, pos: &dyn Fn(usize) -> usize) {
        let quote = ['\\', '\'', '"', '`'];
        let mut next = from;
        while let Some(found) = text[next..to].find("--") {
            let start = next + found;
            let len = ident_len(&text[start..to]);
            next = start + len;
            let before = text[..start].trim_end();
            if len == 2
                || text[..start].ends_with(|c: char| c.is_alphanumeric() || c == '_')
                || text[from..start].rfind("/*") > text[from..start].rfind("*/")
            {
                continue;
            }
            let after = text[next..].trim_start();
            let unquoted = before.trim_end_matches(quote).trim_end();
            let key = after.trim_start_matches(quote).trim_start();
            let whole = after.starts_with(quote) && !key.starts_with('+');
            let (list, built) = if ends_with_var(before) {
                (&mut self.reads, !after.starts_with([')', ',']))
            } else if method(unquoted, "getPropertyValue") {
                (&mut self.reads, !whole)
            } else if method(unquoted, "setProperty") {
                (&mut self.sets, !whole)
            } else if key.starts_with(':') && !unquoted.ends_with('?') {
                (&mut self.sets, false)
            } else {
                continue;
            };
            list.push(Property {
                name: text[start..next].to_string(),
                start: pos(start),
                end: pos(next),
                built,
            });
        }
    }
}

fn method(before: &str, name: &str) -> bool {
    before
        .strip_suffix('(')
        .and_then(|s| s.trim_end().strip_suffix(name))
        .is_some_and(|s| !s.ends_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '$')))
}

fn ident_len(text: &str) -> usize {
    text.find(|c: char| !(c.is_alphanumeric() || matches!(c, '-' | '_')))
        .unwrap_or(text.len())
}

fn ends_with_var(before: &str) -> bool {
    let Some(at) = before.len().checked_sub("var(".len()) else {
        return false;
    };
    before
        .get(at..)
        .is_some_and(|v| v.eq_ignore_ascii_case("var("))
        && !before[..at].ends_with(|c: char| c.is_alphanumeric() || matches!(c, '-' | '_'))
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
        ..Default::default()
    };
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
