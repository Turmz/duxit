//! Inline exceptions: `duxit-ignore <rule-id>[, <rule-id>]: <reason>` in a
//! comment (`<!-- -->`, `/* */` or `//`).
//!
//! A comment on its own line applies to the next line with code (other
//! `duxit-ignore` comments in between are skipped, so they can stack). A
//! comment after code applies to its own line. The reason is required.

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
    let directive_lines: Vec<(usize, usize)> = found
        .iter()
        .map(|(s, e, _)| (index.line_col(*s).0, index.line_col(*e).0))
        .collect();
    let lines: Vec<&str> = src.lines().collect();
    let mut out = Vec::new();
    for (i, (start, end, body)) in found.iter().enumerate() {
        let (start_line, _) = index.line_col(*start);
        let line_start = src[..*start].rfind('\n').map_or(0, |p| p + 1);
        let trailing = !src[line_start..*start].trim().is_empty();
        let target_line = if trailing {
            start_line
        } else {
            let mut l = directive_lines[i].1 + 1;
            while l <= lines.len() {
                let text = lines[l - 1].trim();
                let only_directive = directive_lines
                    .iter()
                    .any(|(s, e)| *s == l && *e == l && is_comment_only(text));
                if !text.is_empty() && !only_directive {
                    break;
                }
                l += 1;
            }
            l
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

fn is_comment_only(line: &str) -> bool {
    line.starts_with("<!--") || line.starts_with("/*") || line.starts_with("//")
}

/// `(comment start, comment end, body after the keyword)`.
fn scan(src: &str) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    for (k, _) in src.match_indices(KEYWORD) {
        let after = k + KEYWORD.len();
        if src[after..]
            .chars()
            .next()
            .is_some_and(|c| !c.is_whitespace())
        {
            continue; // `duxit-ignored`, `duxit-ignore-x`
        }
        let line_start = src[..k].rfind('\n').map_or(0, |p| p + 1);
        let before = src[line_start..k].trim_end();
        let (opener, close) = if before.ends_with("<!--") {
            ("<!--", Some("-->"))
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
    fn multi_line_comment_targets_the_line_after_it() {
        let src = "<!-- duxit-ignore a/b: reason\n     continues here -->\n<input>\n";
        let d = &parse(src)[0];
        assert_eq!(d.reason.as_deref(), Some("reason\n     continues here"));
        assert_eq!(d.target_line, 3);
    }
}
