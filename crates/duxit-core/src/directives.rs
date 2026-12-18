//! Inline exceptions: `duxit-ignore <rule-id>[, <rule-id>]: <reason>` in a
//! comment (`<!-- -->`, `/* */` or `//`).
//!
//! A comment on its own line applies to the next line with code: blank
//! lines and other comments in between, `duxit-ignore` or not and on one
//! line or several, are skipped, so directives can stack. A comment after
//! code applies to its own line. The reason is required.
//!
//! Comments are found by text, not by parsing: `/** ... */` counts, and so
//! does `// duxit-ignore` inside a TypeScript string. In HTML only
//! `<!-- -->` is a comment; `//` and `/* */` there are text.
//!
//! shortcut: in `.ts` all three forms count everywhere, also `//` inside an
//! inline template; split code and template regions if that misleads users.

use crate::lines::LineIndex;

const KEYWORD: &str = "duxit-ignore";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Directive {
    pub rules: Vec<String>,
    /// `None` when the reason is missing or empty.
    pub reason: Option<String>,
    /// Byte range of the comment.
    pub start: usize,
    pub end: usize,
    /// The 1-based line the directive applies to.
    pub target_line: usize,
}

/// Find directives using the comment syntax of the source file.
pub fn parse(src: &str, ext: &str) -> Vec<Directive> {
    let html = ext == "html";
    let jsx = matches!(ext, "jsx" | "tsx" | "js" | "mjs" | "cjs");
    let index = LineIndex::new(src);
    let found = scan(src, html);
    let mut out = Vec::new();
    for (start, end, body) in &found {
        let (start_line, _) = index.line_col(*start);
        let line_start = src[..*start].rfind('\n').map_or(0, |p| p + 1);
        let before = src[line_start..*start].trim();
        let wrapped = jsx
            && before == "{"
            && src[*start..].starts_with("/*")
            && src[*end..].trim_start().starts_with('}');
        let trailing = !before.is_empty() && !wrapped;
        let target_line = if trailing {
            start_line
        } else {
            next_code_line(
                src,
                &index,
                if wrapped { line_start } else { *end },
                html,
                jsx,
            )
        };
        let (ids, reason) = match body.split_once(':') {
            Some((ids, reason)) => (ids, Some(reason.trim())),
            None => (body.as_str(), None),
        };
        out.push(Directive {
            rules: ids
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect(),
            reason: reason.filter(|r| !r.is_empty()).map(str::to_string),
            start: *start,
            end: *end,
            target_line,
        });
    }
    out
}

/// The 1-based line of the first code after byte `from` (the end of a
/// directive), skipping whitespace and comments, also several comments on
/// one line. Code right after the directive on its own line counts. Past
/// the last line when there is no code.
fn next_code_line(src: &str, index: &LineIndex, from: usize, html: bool, jsx: bool) -> usize {
    let mut pos = from;
    loop {
        let rest = &src[pos..];
        let text = rest.trim_start();
        pos += rest.len() - text.len();
        let skip = if text.is_empty() {
            None
        } else if jsx && let Some(n) = jsx_comment_len(text) {
            Some(n)
        } else if let Some(body) = text.strip_prefix("<!--") {
            body.find("-->").map(|p| 4 + p + 3)
        } else if let Some(body) = text.strip_prefix("/*").filter(|_| !html) {
            body.find("*/").map(|p| 2 + p + 2)
        } else if !html && text.starts_with("//") {
            Some(text.find('\n').unwrap_or(text.len()))
        } else {
            return index.line_col(pos).0;
        };
        match skip {
            Some(n) => pos += n,
            None => break, // end of file or unclosed comment: no code follows
        }
    }
    index.line_col(src.len()).0 + 1
}

/// Skip the entire JSX expression, including braces, for stacked comments.
fn jsx_comment_len(text: &str) -> Option<usize> {
    let body = text.strip_prefix('{')?.trim_start().strip_prefix("/*")?;
    let (_, after) = body.split_once("*/")?;
    let rest = after.trim_start().strip_prefix('}')?;
    Some(text.len() - rest.len())
}

/// `(comment start, comment end, body after the keyword)`.
fn scan(src: &str, html: bool) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    for (k, _) in src.match_indices(KEYWORD) {
        let after = k + KEYWORD.len();
        let rest = &src[after..];
        let boundary = rest.starts_with("-->")
            || rest.starts_with("*/")
            || rest
                .chars()
                .next()
                .is_none_or(|c| c.is_whitespace() || c == ':');
        if !boundary {
            continue; // `duxit-ignored`, `duxit-ignore-x`, `duxit-ignore,`
        }
        let line_start = src[..k].rfind('\n').map_or(0, |p| p + 1);
        let before = src[line_start..k].trim_end();
        let (opener, close) = if before.ends_with("<!--") {
            ("<!--", Some("-->"))
        } else if html {
            continue; // `//` and `/* */` are text in HTML
        } else if before.ends_with("/**") {
            ("/**", Some("*/"))
        } else if before.ends_with("/*") {
            ("/*", Some("*/"))
        } else if before.ends_with("//") {
            ("//", None)
        } else {
            continue; // not in a comment
        };
        let start = line_start + before.len() - opener.len();
        let line_end = src[after..].find('\n').map_or(src.len(), |p| after + p);
        let (body_end, end) = match close.and_then(|c| src[after..].find(c).map(|p| (p, c))) {
            Some((p, c)) => (after + p, after + p + c.len()),
            None => (line_end, line_end),
        };
        out.push((start, end, src[after..body_end].trim().to_string()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(src: &str) -> Vec<Directive> {
        super::parse(src, "ts")
    }

    fn summary(src: &str) -> Vec<(Vec<String>, Option<String>, usize)> {
        parse(src)
            .into_iter()
            .map(|d| (d.rules, d.reason, d.target_line))
            .collect()
    }

    #[test]
    fn comment_forms_and_targets() {
        let src = "<!-- duxit-ignore a/b: legacy toggle -->\n\
                   <input type=\"checkbox\">\n\
                   <input> <!-- duxit-ignore a/b, c/d: two rules -->\n\
                   // duxit-ignore x/y: stacked\n\
                   /* duxit-ignore z/w: also stacked */\n\
                   \n\
                   const a = 1;\n";
        assert_eq!(
            summary(src),
            [
                (vec!["a/b".into()], Some("legacy toggle".into()), 2),
                (
                    vec!["a/b".into(), "c/d".into()],
                    Some("two rules".into()),
                    3
                ),
                (vec!["x/y".into()], Some("stacked".into()), 7),
                (vec!["z/w".into()], Some("also stacked".into()), 7),
            ]
        );
    }

    #[test]
    fn missing_reason_and_non_comments() {
        let src = "<!-- duxit-ignore a/b -->\n<i></i>\n<!-- duxit-ignore a/b:   -->\n<b></b>\n\
                   <p>The word duxit-ignore in text is not a directive.</p>\n\
                   <!-- duxit-ignored a/b: x -->\n/*\n duxit-ignore a/b: in block\n*/\n<u></u>\n";
        assert_eq!(
            summary(src),
            [(vec!["a/b".into()], None, 2), (vec!["a/b".into()], None, 4)]
        );
    }

    #[test]
    fn plain_and_multi_line_comments_are_skipped() {
        let src = "<!-- duxit-ignore a/b: legacy -->\n\
                   <!-- duxit-ignore c/d: reason\n     continued -->\n\
                   <!-- why this is here -->\n\
                   /* a plain\n   block */\n\
                   // line comment\n\
                   <input>\n\
                   <!-- duxit-ignore e/f: x -->\n\
                   <!-- note --> <b></b>\n";
        let targets: Vec<usize> = parse(src).iter().map(|d| d.target_line).collect();
        assert_eq!(targets, [8, 8, 10]);
    }

    #[test]
    fn colon_or_close_right_after_the_keyword() {
        let src = "<!-- duxit-ignore: legacy -->\n<i></i>\n<!-- duxit-ignore-->\n<b></b>\n\
                   /** duxit-ignore a/b: jsdoc */\nconst x = 1;\n<!-- duxit-ignored: x -->\n";
        assert_eq!(
            summary(src),
            [
                (vec![], Some("legacy".into()), 2),
                (vec![], None, 4),
                (vec!["a/b".into()], Some("jsdoc".into()), 6),
            ]
        );
    }

    #[test]
    fn unclosed_comment_has_no_target_code() {
        let d = &parse("// duxit-ignore a/b: x\n<!-- open\n<input>\n")[0];
        assert!(d.target_line > 3, "{}", d.target_line);
    }

    #[test]
    fn code_after_a_leading_directive_is_its_target() {
        let src = "<!-- duxit-ignore a/b: legacy --> <ui-checkbox></ui-checkbox>\n<input>\n";
        assert_eq!(parse(src)[0].target_line, 1);
    }

    #[test]
    fn several_comments_on_one_line_are_skipped() {
        let src = "<!-- duxit-ignore a/b: x -->\n<!-- owner --> <!-- migration pending -->\n<input>\n\
                   <!-- duxit-ignore a/b: y -->\n<!-- one --> <!-- two --> <b></b>\n";
        let targets: Vec<usize> = parse(src).iter().map(|d| d.target_line).collect();
        assert_eq!(targets, [3, 5]);
    }

    #[test]
    fn html_has_only_html_comments() {
        let src = "<!-- duxit-ignore a/b: x -->\n// not a comment\n<input>\n\
                   <p>// duxit-ignore a/b: text</p>\n<p>/* duxit-ignore a/b: text */</p>\n";
        let found = super::parse(src, "html");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].target_line, 2);
    }

    #[test]
    fn a_comma_is_not_a_keyword_boundary() {
        assert!(parse("<!-- duxit-ignore, a/b: r -->\n<i></i>\n").is_empty());
    }

    #[test]
    fn multi_line_comment_targets_the_line_after_it() {
        let src = "<!-- duxit-ignore a/b: reason\n     continues here -->\n<input>\n";
        let d = &parse(src)[0];
        assert_eq!(d.reason.as_deref(), Some("reason\n     continues here"));
        assert_eq!(d.target_line, 3);
    }
}
