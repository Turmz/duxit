//! JS rule functions (PLAN.md decision 8, level 2), run in QuickJS inside
//! the duxit binary: no Node process.
//!
//! A rule file holds the function in a ` ```js ` block and names it in its
//! check block (`js: check`). It is called as `check(file, report)`; see
//! `docs/phase-5.md` for the `file` object and `report`.

use rquickjs::{Context, Runtime};
use serde::Deserialize;
use std::time::{Duration, Instant};

/// A rule function may run this long per file before it is stopped.
const TIME_LIMIT: Duration = Duration::from_secs(1);
const MEMORY_LIMIT: usize = 64 << 20;

/// One `report(node, message, fix)` call.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Report {
    pub start: usize,
    pub end: usize,
    pub message: String,
    pub fix: Option<String>,
}

/// Check that `code` parses and defines function `name`.
pub fn compile(code: &str, name: &str) -> Result<(), String> {
    let script = format!("(function(){{\n{code}\n;return typeof {name};}})()");
    match eval(&script, "")?.as_str() {
        "function" => Ok(()),
        _ => Err(format!("the ```js block defines no function `{name}`")),
    }
}

/// Call function `name` from `code` with `input` (the `file` object, as
/// JSON) and return its reports.
// shortcut: a new runtime per rule and file (about a millisecond); keep one
// per thread if JS rules show up in profiles.
pub fn run(code: &str, name: &str, input: &str) -> Result<Vec<Report>, String> {
    let script = format!(
        "(function(__input){{\n{code}\n;return (function(){{\
         const hits = [];\
         {name}(JSON.parse(__input), function(node, message, fix) {{\
           if (node == null || typeof node.start !== 'number' || typeof node.end !== 'number')\
             throw new TypeError('report(node, message): node needs number `start` and `end`');\
           hits.push({{start: node.start, end: node.end, message: String(message),\
                      fix: fix == null ? null : String(fix)}});\
         }});\
         return JSON.stringify(hits);}})();}})(globalThis.__duxitInput)"
    );
    let out = eval(&script, input)?;
    serde_json::from_str(&out).map_err(|e| format!("bad reports: {e}"))
}

/// Evaluate `script` with `globalThis.__duxitInput = input`; the result as
/// a string, or the JS error.
fn eval(script: &str, input: &str) -> Result<String, String> {
    let rt = Runtime::new().map_err(|e| e.to_string())?;
    rt.set_memory_limit(MEMORY_LIMIT);
    let deadline = Instant::now() + TIME_LIMIT;
    rt.set_interrupt_handler(Some(Box::new(move || Instant::now() > deadline)));
    let ctx = Context::full(&rt).map_err(|e| e.to_string())?;
    ctx.with(|ctx| {
        let fail = |e: rquickjs::Error| match e {
            rquickjs::Error::Exception => {
                let v = ctx.catch();
                match v.as_exception() {
                    Some(x) => x.message().unwrap_or_else(|| "exception".into()),
                    None if Instant::now() > deadline => {
                        format!("stopped after {} s", TIME_LIMIT.as_secs())
                    }
                    None => format!("{v:?}"),
                }
            }
            e => e.to_string(),
        };
        ctx.globals().set("__duxitInput", input).map_err(fail)?;
        ctx.eval::<String, _>(script).map_err(fail)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULE: &str = "function check(file, report) {\n\
        for (const el of file.elements) if (el.name === 'marquee') report(el, 'no <' + el.name + '>', 'p');\n\
        }";

    #[test]
    fn runs_and_reports() {
        compile(RULE, "check").unwrap();
        let input = r#"{"elements":[{"name":"marquee","start":3,"end":12},{"name":"p","start":0,"end":1}]}"#;
        assert_eq!(
            run(RULE, "check", input).unwrap(),
            [Report {
                start: 3,
                end: 12,
                message: "no <marquee>".into(),
                fix: Some("p".into())
            }]
        );
    }

    #[test]
    fn errors_are_reported_not_fatal() {
        assert!(compile("function check( {", "check").is_err());
        assert!(
            compile("function other() {}", "check")
                .unwrap_err()
                .contains("no function `check`")
        );
        let e = run("function check(f, r) { r({}, 'x'); }", "check", "{}").unwrap_err();
        assert!(e.contains("needs number"), "{e}");
        let e = run("function check() { for (;;) {} }", "check", "{}").unwrap_err();
        assert!(!e.is_empty());
    }
}
