//! Rule files: `.duxit/rules/<name>.md`.
//!
//! ````md
//! ---
//! id: acme/no-native-checkbox
//! severity: error
//! files: ["**/*.html", "**/*.ts"]
//! ignore: ["packages/ui/**"]
//! ---
//! Prose: why the rule exists. Shown to agents as the "why".
//!
//! ```check
//! template.element: input[type=checkbox]
//! ```
//!
//! ```fail
//! <input type="checkbox">
//! ```
//!
//! ```pass
//! <ui-checkbox />
//! ```
//! ````
//!
//! The front matter is YAML, checked against `schema/rule.v0.json`. A
//! fixture block may name its language after the kind: ` ```fail ts ` is a
//! `.ts` file whose inline templates are checked; `js`, `mjs`, `cjs`, `scss` and `css` too. The
//! default is `html`. The fixture is checked as `fixture.<lang>` at the
//! root of a temporary project.
//!
//! A ` ```file <path> ` block adds a file to that project, for the fixtures
//! after it: an XLF file, a token stylesheet, a component, or `duxit.json`
//! to set the rule's options.

use crate::pattern::Check;
use crate::schema::Schema;
use crate::{Error, Result};
use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Rule {
    pub id: String,
    pub severity: Severity,
    /// Globs the rule applies to. Defaults to [`DEFAULT_TEMPLATE_FILES`] for element selectors.
    pub files: Vec<String>,
    pub ignore: Vec<String>,
    pub requires: Vec<Requirement>,
    pub fix: Fix,
    pub message: Option<String>,
    /// Options a project may set in `duxit.json`, with their defaults.
    pub options: BTreeMap<String, serde_json::Value>,
    /// The rule's Markdown body without the check and fixture blocks.
    pub prose: String,
    pub check: Check,
    /// The ` ```js rule ` block, for `js:` patterns.
    pub js: Option<String>,
    pub fixtures: Vec<Fixture>,
    /// The rule file, if it was loaded from disk.
    pub path: Option<PathBuf>,
}

/// Files a template rule applies to when it has no `files`.
pub const DEFAULT_TEMPLATE_FILES: &[&str] = &[
    "**/*.html",
    "**/*.ts",
    "**/*.jsx",
    "**/*.tsx",
    "**/*.vue",
    "**/*.svelte",
    "**/*.js",
    "**/*.mjs",
    "**/*.cjs",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Warning,
    Error,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Warning => "warning",
            Severity::Error => "error",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fix {
    #[default]
    None,
    Safe,
    Patch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fixture {
    pub expect: Expect,
    /// `html`, `ts`, `scss` or `css`.
    pub lang: String,
    pub code: String,
    /// `(path, text)` of the ` ```file ` blocks before this fixture.
    pub files: Vec<(String, String)>,
    /// 1-based line of the opening fence in the rule file.
    pub line: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expect {
    /// ` ```fail `: the rule must report at least one problem.
    Fail,
    /// ` ```pass `: the rule must report nothing.
    Pass,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Requirement {
    #[serde(deserialize_with = "input_globs")]
    pub files: Vec<String>,
    pub run: Option<String>,
}

fn input_globs<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<String>, D::Error> {
    Ok(Globs::deserialize(d)?.into_vec())
}

#[derive(Deserialize)]
struct FrontMatter {
    id: String,
    severity: Severity,
    #[serde(default)]
    files: Globs,
    #[serde(default)]
    ignore: Globs,
    #[serde(default)]
    requires: Vec<Requirement>,
    #[serde(default)]
    fix: Fix,
    message: Option<String>,
    #[serde(default)]
    options: BTreeMap<String, serde_json::Value>,
}

#[derive(Deserialize, Default)]
#[serde(untagged)]
pub(crate) enum Globs {
    #[default]
    None,
    One(String),
    Many(Vec<String>),
}

impl Globs {
    pub(crate) fn into_vec(self) -> Vec<String> {
        match self {
            Globs::None => vec![],
            Globs::One(g) => vec![g],
            Globs::Many(v) => v,
        }
    }
}

/// Does `body` have a ```check block, as [`Rule::parse`] reads it?
pub fn has_check(body: &str) -> bool {
    Parser::new(body).any(|event| {
        matches!(event, Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info)))
            if info.split_whitespace().next() == Some("check"))
    })
}

impl Rule {
    /// Parse a rule file. `what` names the file in error messages.
    pub fn parse(text: &str, what: &str) -> Result<Self> {
        let err = |msg: String| Error::new(format!("{what}: {msg}"));
        let (yaml, body, body_line) = split_front_matter(text).ok_or_else(|| {
            err("missing front matter (the file must start with a `---` line)".into())
        })?;
        let value: serde_json::Value = if yaml.trim().is_empty() {
            serde_json::Value::Object(Default::default())
        } else {
            serde_saphyr::from_str(yaml)
                .map_err(|e| err(format!("front matter is not valid YAML: {e}")))?
        };
        Schema::Rule.validate(&value, &format!("{what} front matter"))?;
        let fm: FrontMatter =
            serde_json::from_value(value).map_err(|e| err(format!("front matter: {e}")))?;

        for entry in &fm.requires {
            for glob in &entry.files {
                if glob.trim().is_empty()
                    || glob.chars().any(char::is_control)
                    || glob.starts_with('/')
                    || glob.contains(['\\', ':'])
                    || glob.split('/').any(|p| p == "..")
                {
                    return Err(err(format!(
                        "requires.files must be project-relative: `{glob}`"
                    )));
                }
            }
            crate::engine::globs(&entry.files, &format!("{what} requires.files"))?;
        }
        let mut check = None;
        let mut js: Option<String> = None;
        let mut fixtures = Vec::new();
        let mut files: Vec<(String, String)> = Vec::new();
        let mut prose = String::new();
        let mut last = 0;
        let index = crate::lines::LineIndex::new(body);
        let mut events = Parser::new(body).into_offset_iter();
        while let Some((event, range)) = events.next() {
            let Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) = event else {
                continue;
            };
            let mut words = info.split_whitespace();
            let kind = words.next().unwrap_or("");
            if !matches!(kind, "check" | "fail" | "pass" | "file" | "js") {
                continue;
            }
            let lang = words.next().map(str::to_string);
            // Only ```js rule is rule code; a plain ```js block is an example
            // in the prose.
            if kind == "js" && lang.as_deref() != Some("rule") {
                continue;
            }
            let mut code = String::new();
            let mut end = range.end;
            for (e, r) in events.by_ref() {
                match e {
                    Event::Text(t) => code.push_str(&t),
                    Event::End(TagEnd::CodeBlock) => {
                        end = r.end;
                        break;
                    }
                    _ => {}
                }
            }
            prose.push_str(&body[last..range.start]);
            last = end;
            let line = body_line + index.line_col(range.start).0 - 1;
            match kind {
                "file" => {
                    let path = lang.unwrap_or_default();
                    let safe = !path.is_empty()
                        && !path.starts_with('/')
                        // Exclude Windows drive prefixes and alternate streams on every host.
                        && !path.contains(['\\', ':'])
                        && path
                            .split('/')
                            .all(|c| !c.is_empty() && c != "." && c != "..");
                    if !safe {
                        return Err(err(format!(
                            "line {line}: a ```file block needs a relative path without `..` or `:` (```file src/x.xlf)"
                        )));
                    }
                    files.retain(|(p, _)| p != &path);
                    files.push((path, code));
                }
                "js" => {
                    if js.is_some() {
                        return Err(err(format!("line {line}: more than one ```js rule block")));
                    }
                    js = Some(code);
                }
                "check" => {
                    if check.is_some() {
                        return Err(err(format!("line {line}: more than one ```check block")));
                    }
                    check =
                        Some(Check::parse(&code).map_err(|e| err(format!("line {line}: {e}")))?);
                }
                _ => {
                    let lang = lang.unwrap_or_else(|| "html".into());
                    if !crate::engine::EXTENSIONS.contains(&lang.as_str()) {
                        return Err(err(format!(
                            "line {line}: fixture language `{lang}` is not supported ({})",
                            crate::engine::EXTENSIONS.join(", ")
                        )));
                    }
                    fixtures.push(Fixture {
                        expect: if kind == "fail" {
                            Expect::Fail
                        } else {
                            Expect::Pass
                        },
                        lang,
                        code,
                        files: files.clone(),
                        line,
                    });
                }
            }
        }
        prose.push_str(&body[last..]);
        let check: Check = check.ok_or_else(|| err("no ```check block".into()))?;
        for p in &check.patterns {
            if let crate::pattern::Pattern::Js(name) = p {
                let code = js
                    .as_deref()
                    .ok_or_else(|| err(format!("`js: {name}` needs a ```js rule block")))?;
                crate::js::compile(code, name)
                    .map_err(|e| err(format!("```js rule block: {e}")))?;
            }
        }

        let mut files = fm.files.into_vec();
        if files.is_empty() {
            use crate::pattern::Pattern;
            let scripts = check.patterns.iter().any(|p| {
                matches!(
                    p,
                    Pattern::TemplateElement(_)
                        | Pattern::Call(_)
                        | Pattern::Import(_)
                        | Pattern::Member(_)
                        | Pattern::Template(_)
                ) || matches!(p, Pattern::Builtin(name) if name == "restricted-import")
            });
            let styles = check
                .patterns
                .iter()
                .any(|p| matches!(p, Pattern::AtRule(_) | Pattern::Declaration(_)));
            let defaults = if scripts {
                DEFAULT_TEMPLATE_FILES
            } else if styles {
                &["**/*.vue", "**/*.svelte"]
            } else {
                &["**/*.html", "**/*.ts"]
            };
            files = defaults.iter().map(|s| s.to_string()).collect();
            if styles {
                files.extend(["**/*.scss".to_string(), "**/*.css".to_string()]);
            }
        }
        Ok(Rule {
            id: fm.id,
            severity: fm.severity,
            files,
            ignore: fm.ignore.into_vec(),
            requires: fm.requires,
            fix: fm.fix,
            message: fm.message,
            options: fm.options,
            prose: tidy(&prose),
            check,
            js,
            fixtures,
            path: None,
        })
    }

    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| Error::new(format!("{}: {e}", path.display())))?;
        let mut rule = Self::parse(&text, &path.display().to_string())?;
        rule.path = Some(path.to_path_buf());
        Ok(rule)
    }
}

/// Load every `*.md` file in `dir`, sorted by file name. Each file gives its
/// own result, so `test-rules` can report every broken rule. A missing
/// directory gives no rules.
pub fn load_dir(dir: &Path) -> Result<Vec<(PathBuf, Result<Rule>)>> {
    Ok(markdown_paths(dir)?
        .into_iter()
        .map(|p| {
            let r = Rule::load(&p);
            (p, r)
        })
        .collect())
}

pub(crate) fn markdown_paths(dir: &Path) -> Result<Vec<PathBuf>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(Error::new(format!("{}: {e}", dir.display()))),
    };
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| Error::new(format!("{}: {e}", dir.display())))?;
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "md") && path.is_file() {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths)
}

/// Split `---\n<yaml>\n---\n<body>`. Returns the YAML, the body and the
/// 1-based line where the body starts.
pub(crate) fn split_front_matter(text: &str) -> Option<(&str, &str, usize)> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text.split_inclusive('\n');
    if lines.next()?.trim_end() != "---" {
        return None;
    }
    let yaml_start = text.find('\n')? + 1;
    let mut offset = yaml_start;
    for (line, l) in (2..).zip(lines) {
        if l.trim_end() == "---" {
            return Some((
                &text[yaml_start..offset],
                &text[offset + l.len()..],
                line + 1,
            ));
        }
        offset += l.len();
    }
    None
}

/// Trim, and collapse runs of blank lines left by removed blocks.
fn tidy(prose: &str) -> String {
    let mut out = String::new();
    let mut blank = 0;
    for line in prose.trim().lines() {
        if line.trim().is_empty() {
            blank += 1;
            continue;
        }
        if !out.is_empty() {
            out.push_str(if blank > 0 { "\n\n" } else { "\n" });
        }
        blank = 0;
        out.push_str(line.trim_end());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULE: &str = "---\nid: acme/no-native-checkbox\nseverity: error\n\
        ignore: \"packages/ui/**\"\n---\nUse `ui-checkbox`.\n\n\
        ```check\ntemplate.element: input[type=checkbox]\n```\n\nMore prose.\n\n\
        ```fail\n<input type=\"checkbox\">\n```\n\n```pass ts\n@Component({template: ''})\nclass A {}\n```\n";

    #[test]
    fn script_patterns_respect_explicit_files() {
        let source = RULE.replace(
            "template.element: input[type=checkbox]",
            "ts.import: legacy",
        );
        let rule = Rule::parse(&source, "r.md").unwrap();
        for glob in ["**/*.js", "**/*.mjs", "**/*.cjs"] {
            assert!(rule.files.iter().any(|file| file == glob));
        }
        let limited = source.replace("severity: error", "severity: error\nfiles: ['**/*.ts']");
        assert_eq!(Rule::parse(&limited, "r.md").unwrap().files, ["**/*.ts"]);
    }

    #[test]
    fn parses_front_matter_check_prose_and_fixtures() {
        let r = Rule::parse(RULE, "r.md").unwrap();
        assert_eq!(r.id, "acme/no-native-checkbox");
        assert_eq!(r.severity, Severity::Error);
        assert_eq!(r.files, DEFAULT_TEMPLATE_FILES);
        assert_eq!(r.ignore, ["packages/ui/**"]);
        assert_eq!(r.prose, "Use `ui-checkbox`.\n\nMore prose.");
        assert_eq!(r.check.patterns.len(), 1);
        assert_eq!(r.fixtures.len(), 2);
        assert_eq!(r.fixtures[0].expect, Expect::Fail);
        assert_eq!(r.fixtures[0].line, 14);
        assert_eq!(r.fixtures[0].code, "<input type=\"checkbox\">\n");
        assert_eq!(r.fixtures[1].lang, "ts");
    }

    #[test]
    fn file_blocks_belong_to_the_fixtures_after_them() {
        let text = RULE.replace(
            "```pass ts\n",
            "```file src/a.xlf\nA\n```\n\n```file src/a.xlf\nB\n```\n\n```pass scss\n",
        );
        let r = Rule::parse(&text, "r.md").unwrap();
        assert!(r.fixtures[0].files.is_empty());
        assert_eq!(
            r.fixtures[1].files,
            [("src/a.xlf".to_string(), "B\n".to_string())]
        );
        assert_eq!(r.fixtures[1].lang, "scss");
        assert!(!r.prose.contains("```"), "{}", r.prose);
    }

    #[test]
    fn reports_rule_errors() {
        let no_check = RULE.replace(
            "```check\ntemplate.element: input[type=checkbox]\n```\n",
            "",
        );
        for (text, want) in [
            ("# no front matter\n", "missing front matter"),
            ("---\nid: a/b\n", "missing front matter"),
            ("---\nid: [a\n---\n", "not valid YAML"),
            ("---\nid: NoScope\nseverity: error\n---\n", "/id"),
            ("---\nid: a/b\nseverity: loud\n---\n", "/severity"),
            ("---\nid: a/b\nseverity: error\ncolor: red\n---\n", "color"),
            ("---\nseverity: error\n---\n", "id"),
            (no_check.as_str(), "no ```check block"),
            (
                &RULE.replace("```fail\n", "```fail less\n"),
                "fixture language `less`",
            ),
            (
                &RULE.replace("```fail\n", "```file ../x\n"),
                "relative path",
            ),
            (
                &RULE.replace("```fail\n", "```file C:/outside.ts\n"),
                "relative path",
            ),
            (
                &RULE.replace("```fail\n", "```file src/demo.ts:stream\n"),
                "relative path",
            ),
            (&RULE.replace("input[type=checkbox]", "input["), "line 8"),
        ] {
            let err = Rule::parse(text, "r.md").unwrap_err().0;
            assert!(err.contains(want), "{text:?}\n=> {err}");
        }
    }
}
