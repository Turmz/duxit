//! Inline exceptions: `duxit-ignore <rule-id>[, <rule-id>]: <reason>` in a
//! comment (`<!-- -->`, `/* */` or `//`).
//!
//! A comment on its own line applies to the next line with code: blank
//! lines and other comments in between, `duxit-ignore` or not and on one
//! line or several, are skipped, so directives can stack. A comment after
//! code applies to its own line. The reason is required.
//!
//! Comments are found by text, not by parsing: `/** ... */` counts, and so
//! does `// duxit-ignore` inside a TypeScript string.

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

/// Find every `duxit-ignore` comment in `src`.
pub fn parse(src: &str) -> Vec<Directive> {
    let index = LineIndex::new(src);
    let found = scan(src);
    let mut out = Vec::new();
    for (start, end, body) in &found {
        let (start_line, _) = index.line_col(*start);
        let line_start = src[..*start].rfind('\n').map_or(0, |p| p + 1);
        let trailing = !src[line_start..*start].trim().is_empty();
        let target_line = if trailing {
            start_line
        } else {
            next_code_line(src, &index, *end)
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
/// directive), skipping blank lines and comments. Past the last line when
/// there is no code.
fn next_code_line(src: &str, index: &LineIndex, from: usize) -> usize {
    // Start of the line after the one `from` is on.
    let mut pos = src[from..].find('\n').map_or(src.len(), |p| from + p + 1);
    while pos < src.len() {
        let line_end = src[pos..].find('\n').map_or(src.len(), |p| pos + p);
        let line = &src[pos..line_end];
        let text = line.trim_start();
        let at = pos + (line.len() - text.len());
        let close = if text.starts_with("<!--") {
            Some("-->")
        } else if text.starts_with("/*") {
            Some("*/")
        } else if text.starts_with("//") || text.trim().is_empty() {
            None
        } else {
            return index.line_col(pos).0;
        };
        if let Some(close) = close {
            let Some(p) = src[at + 2..].find(close) else {
                break; // unclosed comment: no code follows
            };
            let after = at + 2 + p + close.len();
            let rest_end = src[after..].find('\n').map_or(src.len(), |p| after + p);
            if !src[after..rest_end].trim().is_empty() {
                return index.line_col(after).0; // code after the comment
            }
            pos = rest_end;
        } else {
            pos = line_end;
        }
        pos += 1;
    }
    index.line_col(src.len()).0 + 1
}

/// `(comment start, comment end, body after the keyword)`.
fn scan(src: &str) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    for (k, _) in src.match_indices(KEYWORD) {
        let after = k + KEYWORD.len();
        let rest = &src[after..];
        let boundary = rest.starts_with("-->")
            || rest.starts_with("*/")
            || rest
                .chars()
                .next()
                .is_none_or(|c| c.is_whitespace() || c == ':' || c == ',');
        if !boundary {
            continue; // `duxit-ignored`, `duxit-ignore-x`
        }
        let line_start = src[..k].rfind('\n').map_or(0, |p| p + 1);
        let before = src[line_start..k].trim_end();
        let (opener, close) = if before.ends_with("<!--") {
            ("<!--", Some("-->"))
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
    fn multi_line_comment_targets_the_line_after_it() {
        let src = "<!-- duxit-ignore a/b: reason\n     continues here -->\n<input>\n";
        let d = &parse(src)[0];
        assert_eq!(d.reason.as_deref(), Some("reason\n     continues here"));
        assert_eq!(d.target_line, 3);
    }
}
