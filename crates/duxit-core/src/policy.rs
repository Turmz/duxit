//! Mode × phase: when a problem blocks (PLAN.md decisions 2b and 2d).
//!
//! | mode | phase | new `error` problem | baselined problem | `warning` problem |
//! |---|---|---|---|---|
//! | advisory | any | warning | warning | warning |
//! | strict | edit | error, not blocking | warning | warning |
//! | strict | done, push, ci | **error, blocks** | warning | warning |

use crate::config::Mode;
use crate::rule::Severity;
use serde::Serialize;

/// Where a run happens. `edit` only advises; `done`, `push` and `ci` block
/// in strict mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Edit,
    Done,
    Push,
    Ci,
}

impl Phase {
    pub const ALL: [Phase; 4] = [Phase::Edit, Phase::Done, Phase::Push, Phase::Ci];

    pub fn as_str(self) -> &'static str {
        match self {
            Phase::Edit => "edit",
            Phase::Done => "done",
            Phase::Push => "push",
            Phase::Ci => "ci",
        }
    }
}

/// The effective severity of a problem and whether it blocks.
pub fn classify(mode: Mode, phase: Phase, rule: Severity, baselined: bool) -> (Severity, bool) {
    match mode {
        Mode::Advisory => (Severity::Warning, false),
        Mode::Strict if baselined => (Severity::Warning, false),
        Mode::Strict => (rule, rule == Severity::Error && phase != Phase::Edit),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Severity::{Error, Warning};

    #[test]
    fn every_mode_and_phase() {
        for phase in Phase::ALL {
            let blocks = phase != Phase::Edit;
            // advisory: everything is a warning, nothing blocks
            for (sev, baselined) in [(Error, false), (Error, true), (Warning, false)] {
                assert_eq!(
                    classify(Mode::Advisory, phase, sev, baselined),
                    (Warning, false)
                );
            }
            // strict: a new error blocks except while editing
            assert_eq!(
                classify(Mode::Strict, phase, Error, false),
                (Error, blocks),
                "{phase:?}"
            );
            // a baselined error stays a warning
            assert_eq!(classify(Mode::Strict, phase, Error, true), (Warning, false));
            // a warning rule never blocks
            assert_eq!(
                classify(Mode::Strict, phase, Warning, false),
                (Warning, false)
            );
            assert_eq!(
                classify(Mode::Strict, phase, Warning, true),
                (Warning, false)
            );
        }
    }
}
