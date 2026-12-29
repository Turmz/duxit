//! JS rule functions (PLAN.md decision 8, level 2), run in QuickJS inside
//! the duxit binary: no Node process.
//!
//! A rule file holds the function in a ` ```js rule ` block and names it in its
//! check block (`js: check`). It is called as `check(file, report)`; see
//! `docs/rule-api.md` for the `file` object and `report`.

use rquickjs::{CatchResultExt, CaughtError, Context, Ctx, Function, Persistent, Runtime};
use serde::Deserialize;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// A rule function may run this long per file before it is stopped.
const TIME_LIMIT: Duration = Duration::from_secs(1);
const MEMORY_LIMIT: usize = 64 << 20;
/// An engine that ran a larger input than this is not kept, to free its
/// memory: a new one costs little next to such a file.
const KEEP_LIMIT: usize = 128 << 10;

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
    match Engine::new()?
        .with(|ctx| ctx.eval::<String, _>(script))?
        .as_str()
    {
        "function" => Ok(()),
        _ => Err(format!("the ```js rule block defines no function `{name}`")),
    }
}

/// Call function `name` from `code` with `input` (the `file` object, as
/// JSON, without `options`) and `options` (JSON), and return its reports.
/// Offsets are UTF-16 code units, as JS counts them.
///
/// Each rule keeps its engine for the next file: a new one costs more than
/// most rules. The rule's own code runs again for each file, so its
/// variables start fresh.
pub fn run(code: &str, name: &str, input: &str, options: &str) -> Result<Vec<Report>, String> {
    thread_local!(static RULES: RefCell<HashMap<(String, String), Rule>> = RefCell::default());
    let key = (code.to_owned(), name.to_owned());
    // Taken out while it runs: a rule that fails does not go back, so what
    // it left behind cannot reach the next file.
    let mut kept = RULES.with_borrow_mut(|r| r.remove(&key));
    let (rule, out) = loop {
        let reused = kept.is_some();
        let rule = match kept.take() {
            Some(rule) => rule,
            None => Rule::new(code, name)?,
        };
        match rule.call(input, options) {
            // Earlier files may be the cause, so a new engine decides.
            Err(_) if reused && !rule.engine.timed_out() => {}
            out => break (rule, out?),
        }
    };
    let (clean, reports): (bool, Vec<Report>) =
        serde_json::from_str(&out).map_err(|e| format!("bad reports: {e}"))?;
    // Duxit never runs promise jobs, so they would stay for good.
    if clean && !rule.engine.runtime.is_job_pending() && input.len() < KEEP_LIMIT {
        RULES.with_borrow_mut(|r| {
            // An editor session sees a new rule for each edit of a rule file.
            if r.len() >= 256 {
                r.clear();
            }
            r.insert(key, rule);
        });
    }
    Ok(reports)
}

/// A compiled rule. The fields drop in this order: QuickJS needs the
/// function gone before its engine.
struct Rule {
    /// Takes `input` and `options`. Returns JSON: could all added globals be
    /// removed, and the reports.
    function: Persistent<Function<'static>>,
    engine: Engine,
}

impl Rule {
    fn new(code: &str, name: &str) -> Result<Self, String> {
        let engine = Engine::new()?;
        let function = engine.with(|ctx| {
            let function: Function = ctx.eval(wrapper(code, name))?;
            Ok(Persistent::save(ctx, function))
        })?;
        Ok(Self { function, engine })
    }

    fn call(&self, input: &str, options: &str) -> Result<String, String> {
        self.engine
            .with(|ctx| self.function.clone().restore(ctx)?.call((input, options)))
    }
}

fn wrapper(code: &str, name: &str) -> String {
    // The rule is passed in as `rule`, outside the wrapper, so the names in
    // the wrapper and in the rule can never clash. Globals that a rule adds are
    // removed after each file.
    format!(
        "(function(rule){{\
         const {{parse, stringify}} = JSON, {{ownKeys, deleteProperty}} = Reflect;\
         const globals = ownKeys(globalThis);\
         const call = function(fn, input, options) {{\
         const hits = [];\
         const file = parse(input); file.options = parse(options);\
         for (const el of file.elements || []) {{\
           const parent = el.parent == null ? null : file.elements[el.parent];\
           Object.defineProperties(el, {{parent: {{value: parent, enumerable: false}}, children: {{value: []}}}});\
           if (parent) parent.children.push(el);\
         }}\
         const ok = (n) => Number.isInteger(n) && n >= 0;\
         const out = fn(file, function(node, message, fix) {{\
           if (node == null || !ok(node.start) || !ok(node.end))\
             throw new TypeError('report(node, message): node needs whole-number `start` and `end` of 0 or more');\
           hits.push({{start: node.start, end: node.end, message: message == null ? '' : String(message),\
                      fix: fix == null ? null : String(fix)}});\
         }});\
         if (out != null && typeof out.then === 'function')\
           throw new TypeError('the rule function must not be async: duxit reads its reports when it returns');\
         let clean = true;\
         for (const key of ownKeys(globalThis)) if (!globals.includes(key)) clean = deleteProperty(globalThis, key) && clean;\
         return '[' + clean + ',' + stringify(hits) + ']';}};\
         return (input, options) => call(rule(), input, options);}})\
         (function(){{\n{code}\n;return {name};}})"
    )
}

/// A QuickJS engine that stops a call after [`TIME_LIMIT`].
struct Engine {
    context: Context,
    runtime: Runtime,
    deadline: Rc<Cell<Instant>>,
}

impl Engine {
    fn new() -> Result<Self, String> {
        let runtime = Runtime::new().map_err(|e| e.to_string())?;
        runtime.set_memory_limit(MEMORY_LIMIT);
        let deadline = Rc::new(Cell::new(Instant::now()));
        let end = deadline.clone();
        runtime.set_interrupt_handler(Some(Box::new(move || Instant::now() > end.get())));
        let context = Context::full(&runtime).map_err(|e| e.to_string())?;
        Ok(Self {
            context,
            runtime,
            deadline,
        })
    }

    /// Is the time of the last call over?
    fn timed_out(&self) -> bool {
        Instant::now() > self.deadline.get()
    }

    /// Run `f`; a JS error becomes its message.
    fn with<T>(&self, f: impl FnOnce(&Ctx) -> rquickjs::Result<T>) -> Result<T, String> {
        self.deadline.set(Instant::now() + TIME_LIMIT);
        self.context.with(|ctx| {
            f(&ctx).catch(&ctx).map_err(|e| match e {
                CaughtError::Exception(x) => x.message().unwrap_or_else(|| "exception".into()),
                CaughtError::Value(_) if self.timed_out() => {
                    format!("stopped after {} s", TIME_LIMIT.as_secs())
                }
                CaughtError::Value(v) => format!("{v:?}"),
                CaughtError::Error(e) => e.to_string(),
            })
        })
    }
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
            run(RULE, "check", input, "{}").unwrap(),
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
        let run = |code| run(code, "check", "{}", "{}");
        let e = run("function check(f, r) { r({}, 'x'); }").unwrap_err();
        assert!(e.contains("whole-number"), "{e}");
        let e = run("function check(f, r) { r({start: 1.5, end: 2}, 'x'); }").unwrap_err();
        assert!(e.contains("whole-number"), "{e}");
        let e = run("function check(f, r) { r({start: -1, end: 2}, 'x'); }").unwrap_err();
        assert!(e.contains("whole-number"), "{e}");
        let e = run("async function check(f, r) { r({start: 0, end: 0}, 'x'); }").unwrap_err();
        assert!(e.contains("must not be async"), "{e}");
        let e = run("function check() { for (;;) {} }").unwrap_err();
        assert!(!e.is_empty());
    }

    #[test]
    fn rule_names_cannot_clash_with_the_wrapper() {
        let code = "function hits(file, report) { report({start: 0, end: 1}, file.options.m); }";
        compile(code, "hits").unwrap();
        let sees = "function check(f, r) { r({start: 0, end: 0}, typeof parse + typeof call); }";
        let r = run(sees, "check", "{}", "{}").unwrap();
        assert_eq!(r[0].message, "undefinedundefined");
        let r = run(code, "hits", "{}", r#"{"m":"hi"}"#).unwrap();
        assert_eq!(r[0].message, "hi");
        // No message: empty, so the engine can use the rule's `message:`.
        let r = run(
            "function check(f, r) { r({start: 0, end: 1}); }",
            "check",
            "{}",
            "{}",
        )
        .unwrap();
        assert_eq!(r[0].message, "");
    }

    #[test]
    fn files_do_not_see_each_other() {
        // Variables of the rule and a global.
        let code = "let n = 0; const re = /a/g;\n\
            function check(f, r) {\n\
              n++;\n\
              globalThis.g = (globalThis.g || 0) + 1;\n\
              if (f.fail) throw new Error('no');\n\
              r({start: 0, end: 0}, [n, g, re.test('a')].join());\n\
            }";
        for input in ["{}", "{}", r#"{"fail":true}"#, "{}"] {
            match run(code, "check", input, "{}") {
                Ok(r) => assert_eq!(r[0].message, "1,1,true"),
                Err(e) => assert!(e.contains("no") && input.contains("fail"), "{e}"),
            }
        }
        // The time limit is for one file, not for all files of the rule.
        let slow = "function check() { const t = Date.now(); while (Date.now() - t < 400); }";
        for _ in 0..4 {
            run(slow, "check", "{}", "{}").unwrap();
        }
    }

    #[test]
    fn memory_and_leftovers_do_not_reach_the_next_file() {
        let rules = [
            // Cyclic garbage: two files together are over the memory limit. The
            // last object starts a collection, which puts off the next one.
            "function check() { const o = {b: new ArrayBuffer(45 << 20)}; o.o = o; o.p = {}; }",
            // A promise job that keeps the file.
            "function check(f) { const a = new ArrayBuffer(40 << 20); Promise.resolve().then(() => a); }",
            // A global that cannot be removed.
            "function check() { if (globalThis.x) throw 1; Object.defineProperty(globalThis, 'x', {value: 1}); }",
            // A built-in that breaks the next file.
            "if (Array.prototype.x) throw 1; Array.prototype.x = 1; function check() {}",
        ];
        for code in rules {
            for file in 0..4 {
                assert_eq!(run(code, "check", "{}", "{}"), Ok(vec![]), "{file}: {code}");
            }
        }
    }
}
