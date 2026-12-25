# JavaScript rule API

Use a JavaScript rule when a [pattern](patterns.md) cannot express the check,
for example "has one attribute but not another". This page is the contract
for the `file` object, `report` and fixes. The
[`clickable-needs-keyboard` plugin rule](../tests/corpus/node_modules/@opticaal/duxit-rules/rules/clickable-needs-keyboard.md)
is a complete example. [Contract tests](../crates/duxit-cli/tests/cli.rs)
(`js_rule_api_contract`) check the facts, reporting and fixes below.

From 1.0.0, this API follows the [compatibility policy](compatibility.md).
New facts and fields can appear in a minor release.

Duxit runs the function in QuickJS inside the duxit binary. No Node process
runs a check.

## The rule file

A JavaScript rule is one Markdown file, like any [rule](rules.md). Put the
function in a ` ```js rule ` block and name it in the check block. A plain
` ```js ` block is only an example in the text.

````md
---
id: team/clickable-needs-keyboard
severity: error
---
Why the rule exists.

```check
js: check
```

```js rule
function check(file, report) {
  for (const el of file.elements) {
    const click = el.attrs.find((a) => a.name === '(click)');
    if (click && el.name !== 'button') report(click, 'use a <button>');
  }
}
```

```fail
<div (click)="open()">Open</div>
```

```pass
<button (click)="open()">Open</button>
```
````

Duxit calls `check(file, report)` once for each file the rule applies to.
**Without `files:`, a JavaScript rule applies to `**/*.html` and `**/*.ts`
only.** Set `files:` to check JSX, Vue, Svelte, JavaScript or style files.

## The `file` object

| Field | Value |
| --- | --- |
| `path` | Path from the project root. |
| `lang` | The file extension: `html`, `ts`, `tsx`, `js`, `mjs`, `cjs`, `jsx`, `vue`, `svelte`, `scss` or `css`. |
| `source` | The whole file. |
| `options` | The rule’s `options:`, with `duxit.json` values applied. |
| `elements` | Template elements. See below. |
| `imports` | Imports: `{source, start, end}`. |
| `calls` | Calls: `{name, member, constructor, args, start, end}`. |

Which facts each file has:

| File | `elements` from | `imports` and `calls` from |
| --- | --- | --- |
| `.html` | The file. | None. |
| `.ts`, `.js`, `.mjs`, `.cjs` | Inline Angular templates (`template:`). | The module. |
| `.jsx`, `.tsx` | JSX and inline templates. | The module. |
| `.vue`, `.svelte` | The component markup. | The component script. |
| `.scss`, `.css` | None. | None. |

An **element** has `name`, `start`, `end` and `attrs`, plus `parent` and
`children` (see [template elements](patterns.md#template-elements)). The
tag name keeps its case. Each attribute has `name`, `value`, `start` and
`end`:

- `name` is the attribute as written: `(click)`, `[x]`, `@click`, `:x`,
  `on:click`, `class:on`, `onClick`. Svelte `{name}` gives `name`. Spreads
  such as `{...props}` are left out.
- `value` is the text of the value, without quotes. It is `null` for a bare
  attribute and for an expression in braces, such as JSX `onClick={go}` or
  Svelte `on:click={go}`. A JSX literal in braces gives its text: a string,
  number, boolean or template literal without `${}`, such as `size={1}`.
- `start` and `end` cover the whole attribute, name and value.

An **import** has the imported module as `source`. Its `start` and `end`
cover the quoted module name, not the whole statement. In JavaScript files,
`require("y")` gives an import and a call. In TypeScript, it gives only
the call.

A **call** has:

- `name`: the called function or method, such as `get` for
  `this.http.get('/u')`.
- `member`: `true` when the call is on an object (`a.b()`).
- `constructor`: `true` for `new Foo()`.
- `args`: one entry for each argument: the string when the argument is a
  string literal or a template literal without `${}`, else `null`.
- `start` and `end`: the whole call expression.

Calls without a plain name are left out: `a['b']()`, `(() => {})()` and
tagged templates.

Duxit does not give a syntax tree, style declarations or parsed template
expressions. Read `file.source` or an attribute `value` for those.

## Locations

`start` and `end` are offsets in `file.source` in UTF-16 code units, as
JavaScript string indexes count them. `file.source.slice(el.start, el.end)`
is the opening tag of the element, such as `<div class="a">`. A fix reported
on an element replaces only that tag. Offsets are also right for inline templates and Vue and Svelte
markup, so a report points into the file that was checked.

## Reporting

`report(node, message, fix)` records one problem:

- `node` is anything with whole-number `start` and `end` of 0 or more:
  an element, an attribute, an import, a call or `{start, end}`.
- `message` is the text shown. Without it, Duxit uses the rule’s
  `message:`, else the rule ID.
- `fix` is the replacement text for the range. See [Fixes](#fixes).

Duxit shows one problem for each range. A second report with the same
`start` and `end` in the same file is dropped.

## Fixes

The rule’s `fix:` front matter decides what happens to the `fix` argument:

| `fix:` | Result |
| --- | --- |
| `safe` | `duxit check --fix`, editor Fix All and quick fixes apply it. |
| `patch` | A review-only suggestion. Duxit shows it and never applies it. |
| `none` or omitted | Duxit discards the replacement. |

In `check --format json`, a review-only problem has a `suggestion` object
with `original` and `replacement` strings. It has no `fix` field. Both strings
refer to the problem’s project-relative `path` and range from `line`, `column`
to `endLine`, `endColumn` (exclusive). Positions start at one and columns
count Unicode scalar values. Check that the source still matches `original`
before using the suggestion.

## Limits and errors

- The function must be synchronous. An `async` function is an error.
- It may run for 1 s and use 64 MiB for each file.
- It has no file, network or module access. `require`, `import()` and
  `console` are not available.
- Do not keep state between files. The code of the rule runs again for each file, and
  globals it added are removed. Do not change built-in objects such as
  `Array.prototype`, or replace existing globals: a later file can see the change.

A rule that throws, reports a range outside the file or ending before it
starts, or goes over a limit gives one problem under the built-in rule
`duxit/rule-error` for that file. Its other reports for that file are
dropped. `duxit/rule-error` is never baselined and cannot be ignored. The
rule’s fixtures fail in `duxit test-rules`.

## Not yet supported

Duxit does not give style declarations or parsed template expressions. The
plugin rules in the test corpus do not need them: the one style rule,
`known-op-token`, needs the [cross-file token index](rules.md#design-tokens-in-styles-templates-and-scripts),
which a single-file fact would not replace. Open an issue with a real rule
before asking for a new fact.

## Plugins

To share rules, publish them in an npm package. See
[making a plugin](phase-5.md#making-a-plugin).
