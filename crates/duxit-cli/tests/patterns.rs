//! Exercise the same fixture gate used when an agent proposes a rule.
use std::process::Command;

fn propose(pattern: &str, lang: &str, fail: &str, pass: &str) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("duxit.json"), "{}").unwrap();
    let rule = format!(
        r#"---
id: example/probe
severity: error
---
Check the proposed pattern.

```check
{pattern}
```

```fail {lang}
{fail}
```

```pass {lang}
{pass}
```
"#
    );
    std::fs::write(root.join("probe.md"), rule).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_duxit"))
        .current_dir(root)
        .args(["propose", "probe.md"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{pattern}: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn template_selectors() {
    for (selector, bad, good) in [
        (
            "p.error",
            r#"@if (ok) { <p class="big error"></p> }"#,
            "<p class='errors'></p>",
        ),
        (
            "p.error",
            "<ng-template><p class='error'></p></ng-template>",
            "<p></p>",
        ),
        (
            "p[class=error]",
            "@if (ok) { <p class='error'></p> }",
            "<p></p>",
        ),
        ("#notice", "<p id='notice'></p>", "<p id='Notice'></p>"),
        (
            "[title*=cat i]",
            "<i title='sCATter'></i>",
            "<i title='car'></i>",
        ),
        (
            "[title~=cat]",
            "<i title='a cat'></i>",
            "<i title='scatter'></i>",
        ),
        (
            "[title^=cat]",
            "<i title='cats'></i>",
            "<i title='bobcat'></i>",
        ),
        (
            "[title$=cat]",
            "<i title='bobcat'></i>",
            "<i title='cats'></i>",
        ),
        (
            "p:empty",
            "<p><!--note--></p>",
            "<p>text</p><p><b></b></p><p> </p><p>{{ label }}</p>",
        ),
        (
            "p:first-child",
            "<div>text<p></p></div>",
            "<div><b></b><p></p></div>",
        ),
        (
            "form:not([(ngSubmit)])",
            "<form></form>",
            "<form (ngSubmit)='go()'></form>",
        ),
        (
            "ui-table:not(:has(.empty, [empty]))",
            "<ui-table></ui-table>",
            "<ui-table><div><p empty></p></div></ui-table>",
        ),
        (
            "label:has(input)",
            "<label><b><input></b></label>",
            "<label></label><input>",
        ),
        (
            "button:not(:has(*))",
            "<button>Hi</button>",
            "<button><i></i></button>",
        ),
        (
            "form ui-button",
            "<form><b><ui-button/></b></form>",
            "<form></form><ui-button/>",
        ),
        (
            "form > input",
            "<form><input></form>",
            "<form><b><input></b></form>",
        ),
        ("b + i", "<b></b>text<i></i>", "<b></b><u></u><i></i>"),
        (
            "b ~ i",
            "<b></b><u></u><i></i>",
            "<div><b></b></div><i></i>",
        ),
        (
            "label:has(> input + b)",
            "<label><input><b></b></label>",
            "<label><div><input><b></b></div></label>",
        ),
    ] {
        propose(&format!("template.element: {selector}"), "html", bad, good);
    }
}

#[test]
fn js_element_links() {
    propose(
        r#"js: check
```

```js rule
function check(file, report) {
  for (const el of file.elements) {
    if (el.name === "input" && el.parent?.name === "label" && el.parent.children[0] === el) report(el, "inside label");
  }
}"#,
        "html",
        "<label><input></label>",
        "<label></label><input>",
    );
}

#[test]
fn script_patterns() {
    for (pattern, bad, good) in [
        (
            "ts.template: ?days=${days}",
            "const url = `/list?days=${days}`",
            "const url = '/list?days=${days}'",
        ),
        (
            "ts.template: *?days=${*}*",
            "go(`/list?days=${count}&a`)",
            "go(`/list?hours=${count}`)",
        ),
        (
            "ts.member: sessionStorage",
            "sessionStorage.getItem('k')",
            "other.getItem('sessionStorage')",
        ),
        (
            "ts.member: sessionStorage",
            "window.sessionStorage.clear()",
            "const sessionStorage = 'ok'",
        ),
        ("ts.call: new Client()", "new Client()", "Client()"),
        (
            "ts.call: sessionStorage.getItem(*)",
            "sessionStorage.getItem(key)",
            "localStorage.getItem(key)",
        ),
        (
            "ts.call: *.set(BYPASS_TOKEN_INTERCEPTOR, true)",
            "ctx.set(BYPASS_TOKEN_INTERCEPTOR, true)",
            "ctx.set('BYPASS_TOKEN_INTERCEPTOR', true); ctx.set(BYPASS_TOKEN_INTERCEPTOR, false)",
        ),
        (
            "ts.call: *.emit(\"*\")",
            "a.emit('done')",
            "a.emit(eventName)",
        ),
        (
            "ts.call: *.emit('cart:*')",
            "a.emit('cart:ready')",
            "a.emit('other')",
        ),
        (
            "ts.import: @opticaal/*/src/**",
            "import '@opticaal/ui/src/lib/card'",
            "import '@opticaal/ui/public'",
        ),
        (
            "ts.import: { Card } from '@team/ui'",
            "import { Card as Box } from '@team/ui'",
            "import { Other as Card } from '@team/ui'",
        ),
    ] {
        propose(pattern, "ts", bad, good);
    }
}

#[test]
fn style_patterns() {
    propose(
        "scss.atrule: @media (max-width: *)",
        "scss",
        "@media (max-width:48rem) { a { color: red; } }",
        "@media (min-width: 22rem) { b {} }",
    );
    propose(
        "scss.declaration: display: *",
        "css",
        ".card { display: grid; }",
        ".card { content: 'display: grid'; }",
    );
    propose(
        "css.declaration: color: red",
        "vue",
        "<style>p { color:red; }</style>",
        "<style>p { color:green; }</style>",
    );
}

#[test]
fn patterns_in_components() {
    propose(
        "template.element: form > p.error",
        "ts",
        "@Component({template: `<form>@if (ok) { <p class='error'></p> }</form>`}) class C {}",
        "@Component({template: `<form><p></p></form>`}) class C {}",
    );
    propose(
        "template.element: button.action:empty",
        "tsx",
        "const b = <button className='action'/>;",
        "const b = <button className='action'>ok</button>;",
    );
    propose(
        "ts.call: sessionStorage.getItem(*)",
        "html",
        "<b>{{ sessionStorage.getItem(key) }}</b>",
        "<b>{{ localStorage.getItem(key) }}</b>",
    );
    propose(
        "ts.template: ?days=${days}",
        "vue",
        "<script>const url = `/list?days=${days}`;</script>",
        "<script>const url = `/list?ids=${ids}`;</script>",
    );
    propose(
        "scss.declaration: --brand: *",
        "css",
        ":root { --brand: red; }",
        ":root { --other: red; }",
    );
    propose(
        "scss.declaration: color: *!important",
        "scss",
        "p { color:red !important; }",
        "p { color:red; }",
    );
}

#[test]
fn rejected_selector_is_an_error_even_with_a_passing_alternative() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("duxit.json"), "{}").unwrap();
    std::fs::write(
        root.join("probe.md"),
        r#"---
id: example/probe
severity: error
---
No silent failures.

```check
template.element: p, div:nth-child(2)
```

```fail
<p></p>
```

```pass
<i></i>
```
"#,
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_duxit"))
        .current_dir(root)
        .args(["propose", "probe.md"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let message = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        message.contains("check line 1")
            && message.contains("unsupported pseudo-class `:nth-child`"),
        "{message}"
    );
    assert!(!root.join(".duxit/proposals/example--probe.md").exists());
}

#[test]
fn jsx_siblings_share_a_parent_or_fragment() {
    let separate = "const a = <label />; const b = <input />;";
    let together = "const pair = <><label /><input /></>;";
    propose("template.element: label + input", "tsx", together, separate);
    propose(
        "template.element: input:first-child",
        "tsx",
        separate,
        together,
    );
    propose(
        "template.element: label ~ input",
        "tsx",
        "const a = <form><label /><b /><input /></form>;",
        "const a = <><label /></>; const b = <><input /></>;",
    );
}

#[test]
fn escaped_dots_select_member_tags() {
    let component = "const a = <ui.Input />;";
    let class = r#"const a = <ui className="Input" />;"#;
    propose(r"template.element: ui\.Input", "tsx", component, class);
    propose("template.element: ui.Input", "tsx", class, component);
}

#[test]
fn css_strings_preserve_whitespace_and_punctuation() {
    propose(
        r#"css.declaration: content: "a b""#,
        "css",
        r#"p { content:"a b"; }"#,
        r#"p { content:"a  b"; }"#,
    );
    propose(
        r#"css.declaration: content: 'a: ( b )'"#,
        "css",
        r#"p { content : 'a: ( b )'; }"#,
        r#"p { content: 'a:(b)'; }"#,
    );
}

#[test]
fn literal_import_queries() {
    propose(
        "ts.import: './logo.svg?raw'",
        "ts",
        "import logo from './logo.svg?raw'",
        "import logo from './logo.svgXraw'",
    );
}

#[test]
fn member_names_ignore_trivia() {
    propose(
        "ts.member: sessionStorage",
        "ts",
        "window. sessionStorage.clear()",
        "window.localStorage.clear()",
    );
    propose(
        "ts.member: window.sessionStorage",
        "vue",
        "<script>window /* object */ . sessionStorage.clear()</script>",
        "<script>other.sessionStorage.clear()</script>",
    );
}

#[test]
fn named_call_receivers_ignore_trivia() {
    propose(
        "ts.call: services.cache.get(*)",
        "ts",
        "services /* comment */ . cache.get(key)",
        "other.cache.get(key)",
    );
}
