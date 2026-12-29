# Writing check patterns

Put one pattern per line in a Markdown rule’s `check` fence. Try it with
`duxit propose path/to/rule.md` before accepting it. Include a `fail` fixture
that should trigger the rule and a `pass` fixture that should stay clean.
See the [paired examples](../crates/duxit-cli/tests/patterns.rs).

## Template elements

```text
template.element: form:not([(ngSubmit)])
template.element: ui-table:not(:has(.empty, [emptyState]))
template.element: button:not(:has(*))
```

The first pattern reports a form without the Angular event binding. The second
reports a table missing both empty-state markers anywhere inside it. The third
reports a button with no element descendants, including a text-only button.
Use `button:empty` to check for missing text as well.

| Selector | What it matches |
| --- | --- |
| `p.error#notice` | A paragraph with class token `error` and ID `notice` |
| `[title*=cat i]` | A title containing `cat`, ignoring ASCII case |
| `[rel~=external]` | A whitespace-separated token |
| `[href^="/"]`, `[src$=".svg"]` | A prefix or suffix |
| `input[type=radio]`, `[role=menu s]` | Equality with HTML casing defaults or explicit exact case |
| `[(ngSubmit)]`, `[[src]]`, `[[(ngModel)]]`, `[[class.active]]` | Angular names as written |
| `form ui-button`, `form > input` | A descendant or direct child |
| `label + input`, `label ~ input` | The next element sibling or any later element sibling |
| `li:first-child` | The first element among siblings |
| `label:has(> input)` | A label containing a direct input child |

Comma lists mean any selector can match. Use `*` for any element.
The matcher sees source elements, including those inside Angular `@if`
and `<ng-template>`. It cannot predict rendered branches, runtime classes
or component output. Class shorthand checks static `class` and JSX
`className` tokens. Unsupported pseudo-classes, invalid operators and
incomplete selectors fail when the rule loads. Nesting is limited to 16 levels.

For a dotted JSX tag such as `<ui.Input />`, change existing rules from
`template.element: ui.Input` to `template.element: ui\.Input`. An unescaped
dot selects a class. JSX siblings must share an enclosing element or
fragment. Separate JSX roots each count as a first child.

In [JavaScript checks](rule-api.md), `el.parent` is the enclosing element or
`null`. `el.children` is an array of direct child elements in source order.
These references point to the same objects as `file.elements`. They are
non-enumerable so serializing an element does not follow a cycle.

```js
function check(file, report) {
  for (const el of file.elements) {
    if (el.name === "label" && el.children.some(child => child.name === "input")) {
      report(el, "Check the nested control");
    }
  }
}
```

## Scripts

```text
ts.template: ?days=${days}
ts.member: sessionStorage
ts.call: new Client()
ts.call: sessionStorage.getItem(*)
ts.call: *.set(BYPASS_TOKEN_INTERCEPTOR, true)
ts.call: *.emit("cart:*")
ts.import: @team/*/src/**
ts.import: { Card } from @team/ui
```

- `ts.template` searches raw text inside backticks. A pattern without
  stars matches a substring. With stars it matches the whole body, so use
  `*?days=${*}*` for any expression and any surrounding text. The question
  mark is literal.
- `ts.member` matches identifier references and dotted accesses, including
  `window.sessionStorage`. Spaces and comments between path segments are
  ignored for both member references and named call receivers. It checks syntax and does not resolve symbols.
- `ts.call` distinguishes constructors, direct functions, named receivers
  and `*.method`. Arguments match in order. Extra arguments are allowed.
  Bare identifiers and booleans match their expressions. An unquoted `*`
  accepts any argument. Quoted `"*"` accepts only static strings and a
  star inside a string matches any substring. Calls also run in supported
  template expressions.
- Plain import specifiers match the package and its subpaths. A query
  such as `./logo.svg?raw` matches literally. In a glob,
  `*` stays inside one path segment and `**` crosses directories. Named
  patterns require all listed names in one static import, using their
  original names before aliasing. For example, `import { Card as Box }`
  matches the last pattern when imported from `@team/ui`.

## Stylesheets

```text
scss.atrule: @media (max-width: *)
scss.declaration: font-size: *px
css.declaration: color: *!important
```

Use either `css.` or `scss.` for both syntaxes. At-rules match their
header without the block or trailing semicolon. Declarations match the
property and value. A star matches any substring. The matcher normalizes
whitespace around colons and inside parentheses, preserving whitespace
inside quoted strings. It does not evaluate
Sass variables or compute the cascade.

Style patterns include CSS, SCSS and supported Vue and Svelte style
blocks by default. Explicit `files` globs take precedence.
