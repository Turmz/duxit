//! Built-in rules: problems duxit itself reports. Their "why" text and link
//! live here; project and plugin rules take theirs from the rule file.

/// A file has a syntax error or is not valid UTF-8.
pub const SYNTAX_ERROR_RULE: &str = "duxit/syntax-error";
/// A `duxit-ignore` comment with no reason, no rule id or an unknown rule id.
pub const INVALID_IGNORE_RULE: &str = "duxit/invalid-ignore";
/// A JS rule failed: it threw, ran too long or reported a bad range.
pub const RULE_ERROR_RULE: &str = "duxit/rule-error";

/// A rule could not run because an input file is missing.
pub const MISSING_INPUT_RULE: &str = "duxit/missing-input";

pub struct Builtin {
    pub id: &'static str,
    pub why: &'static str,
    pub link: &'static str,
}

pub const BUILTINS: &[Builtin] = &[
    Builtin {
        id: MISSING_INPUT_RULE,
        why: "Checking without required inputs can produce false results. Generate the missing files or correct the configured paths. Duxit never runs build commands.",
        link: "https://github.com/Turmz/duxit/blob/master/docs/rules.md#duxitmissing-input",
    },
    Builtin {
        id: SYNTAX_ERROR_RULE,
        why: "duxit could not fully parse this file, so rules may miss problems in it. The \
              cause is a syntax error, text that is not UTF-8, or nesting that is too deep. \
              Fix it first. Set the severity or ignore paths with \
              `rules.\"duxit/syntax-error\"` in duxit.json.",
        link: "https://github.com/Turmz/duxit/blob/master/docs/rules.md#duxitsyntax-error",
    },
    Builtin {
        id: INVALID_IGNORE_RULE,
        why: "Every exception must say why, so reviewers and agents can judge it. Write \
              `duxit-ignore <rule-id>: <reason>` and name a rule that is loaded. Without a \
              reason the comment does not apply.",
        link: "https://github.com/Turmz/duxit/blob/master/docs/rules.md#duxitinvalid-ignore",
    },
    Builtin {
        id: RULE_ERROR_RULE,
        why: "A JS rule failed on this file, so it did not check it. Fix the rule (run \
              `duxit test-rules`). This problem is never baselined and cannot be ignored.",
        link: "https://github.com/Turmz/duxit/blob/master/docs/rule-api.md#limits-and-errors",
    },
];

pub fn get(id: &str) -> Option<&'static Builtin> {
    BUILTINS.iter().find(|b| b.id == id)
}
