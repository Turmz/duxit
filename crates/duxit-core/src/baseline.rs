//! The baseline: `.duxit/baseline.json`. It records known problems by rule,
//! file and a fingerprint of the problem's source text (not line numbers),
//! so unrelated edits do not invalidate it. Identical problems in one file
//! share a fingerprint and are counted.
//!
//! `duxit/invalid-ignore` is never recorded or matched: a broken exception
//! must be fixed, not baselined.

use crate::builtin::{INVALID_IGNORE_RULE, RULE_ERROR_RULE, SYNTAX_ERROR_RULE};
use crate::engine::Problem;
use crate::{Error, Result};
use duxit_parsers::PARSER_CRASHED;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Where the baseline lives, relative to the project root.
pub const BASELINE_FILE: &str = ".duxit/baseline.json";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Baseline {
    pub version: u32,
    pub problems: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub rule: String,
    pub path: String,
    pub fingerprint: String,
    pub count: usize,
    /// For people reading the file; not used for matching.
    pub message: String,
}

type Key = (String, String, String);

fn key(p: &Problem) -> Key {
    (p.rule.clone(), p.path.clone(), p.fingerprint.clone())
}

impl Baseline {
    /// Record `problems`, sorted, with identical ones counted.
    pub fn from_problems(problems: &[Problem]) -> Self {
        let mut map: BTreeMap<Key, (usize, String)> = BTreeMap::new();
        for p in problems.iter().filter(|p| baselinable(p)) {
            map.entry(key(p)).or_insert((0, p.message.clone())).0 += 1;
        }
        Self {
            version: 1,
            problems: map
                .into_iter()
                .map(|((rule, path, fingerprint), (count, message))| Entry {
                    rule,
                    path,
                    fingerprint,
                    count,
                    message,
                })
                .collect(),
        }
    }

    /// Load the baseline, or `None` if the project has none.
    pub fn load(root: &Path) -> Result<Option<Self>> {
        let path = root.join(BASELINE_FILE);
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(Error::new(format!("{BASELINE_FILE}: {e}"))),
        };
        Self::parse(&text).map(Some)
    }

    pub(crate) fn parse(text: &str) -> Result<Self> {
        let b: Baseline = serde_json::from_str(crate::no_bom(text)).map_err(|e| {
            Error::new(format!(
                "{BASELINE_FILE}: {e} (run `duxit baseline` to rebuild it)"
            ))
        })?;
        if b.version != 1 {
            return Err(Error::new(format!(
                "{BASELINE_FILE}: unknown version {} (expected 1)",
                b.version
            )));
        }
        Ok(b)
    }

    pub fn write(&self, root: &Path) -> Result<()> {
        let path = root.join(BASELINE_FILE);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| Error::new(format!("{}: {e}", dir.display())))?;
        }
        let text = serde_json::to_string_pretty(self).expect("baseline serializes") + "\n";
        std::fs::write(&path, text).map_err(|e| Error::new(format!("{BASELINE_FILE}: {e}")))
    }

    /// Mark problems that the baseline covers. Each entry covers at most
    /// `count` problems with its key; extra ones stay new. `problems` must be
    /// in source order: when a file has more identical problems than the
    /// entry counts, the first ones are baselined, even if the new one was
    /// added above them.
    pub fn apply(&self, problems: &mut [Problem]) {
        let mut left: BTreeMap<Key, usize> = self
            .problems
            .iter()
            .map(|e| {
                (
                    (e.rule.clone(), e.path.clone(), e.fingerprint.clone()),
                    e.count,
                )
            })
            .collect();
        for p in problems.iter_mut().filter(|p| baselinable(p)) {
            if let Some(n) = left.get_mut(&key(p))
                && *n > 0
            {
                *n -= 1;
                p.baselined = true;
            }
        }
    }
}

fn baselinable(p: &Problem) -> bool {
    // A crash has no place to recognize it by, and it hides other problems.
    let crashed = p.rule == SYNTAX_ERROR_RULE && p.message.contains(PARSER_CRASHED);
    !crashed
        && !matches!(
            p.rule.as_str(),
            INVALID_IGNORE_RULE | RULE_ERROR_RULE | crate::builtin::MISSING_INPUT_RULE
        )
}

/// A stable 64-bit FNV-1a hash, as 16 hex digits. Stable across platforms
/// and duxit versions, so baselines can be committed.
pub fn fingerprint(rule: &str, text: &str) -> String {
    let normalized: Vec<&str> = text.split_whitespace().collect();
    let bytes: Vec<u8> = rule
        .bytes()
        .chain([0])
        .chain(normalized.join(" ").bytes())
        .collect();
    format!("{:016x}", fnv1a64(&bytes))
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_ignores_whitespace_and_is_stable() {
        let a = fingerprint("a/b", "<input  type=\"checkbox\">");
        assert_eq!(a, fingerprint("a/b", "<input\n    type=\"checkbox\">"));
        assert_ne!(a, fingerprint("a/c", "<input  type=\"checkbox\">"));
        assert_ne!(a, fingerprint("a/b", "<input type=\"radio\">"));
        // Published FNV-1a 64 test vectors.
        assert_eq!(fnv1a64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a64(b"a"), 0xaf63_dc4c_8601_ec8c);
        // Pinned: a change here invalidates every committed baseline.
        assert_eq!(fingerprint("", ""), "af63bd4c8601b7df");
    }
}
