# Built-in rules

duxit reports these itself. Project rules live in rule files (`.duxit/rules/*.md`).

## Standard rules

`duxit init` enables `@duxit/standard-rules` alongside `@duxit/angular` in new
projects. To opt in on an existing project, add `@duxit/standard-rules` to the
`plugins` array. Both plugins ship inside the binary and work independently.

All nine [standard rules](../crates/duxit-core/plugins/standard-rules/) start
as warnings. They leave the choice of replacement to the developer.

| Rule | What triggers it |
| --- | --- |
| `duxit/no-positive-tabindex` | A positive static tab index changes keyboard order. |
| `duxit/no-hidden-tabstop` | A link, form control or explicitly tabbable element has `aria-hidden="true"`. |
| `duxit/min-input-font-size` | Input, textarea or select text below 16px or 1rem can trigger automatic zoom on focus in iPhone Safari. |
| `duxit/no-zoom-lock` | A viewport disables user scaling or sets a maximum scale below 2. |
| `duxit/no-obsolete-html` | A presentation element such as `marquee`, `blink` or `center`. |
| `duxit/no-javascript-url` | A literal `javascript:` destination on a link or image map area. |
| `duxit/no-nested-light-dark` | Nested color choices, including references to a unique custom property defined with `light-dark()` in the same declaration block. |
| `duxit/i18n-attribute-exists` | An Angular translation marker such as `i18n-title` has no corresponding attribute or binding. |
| `duxit/no-legacy-animations` | An import of `@angular/animations` or one of its subpaths. |

For a small literal font size in a stylesheet, `duxit/min-input-font-size`
suggests `1rem` assuming a 16px root. A root font-size declaration in the
same stylesheet or component suppresses the preview. Inline attributes and utility classes still get advice
without a replacement. If `duxit/no-px` also applies, `--fix` can convert
`14px` to `0.875rem` while preserving the size. Increasing it to `1rem`
remains a separate decision.

The accessibility checks use static attributes on the element itself. They cannot
determine runtime focus order, ancestor visibility or the full CSS cascade.
For example, keep this project's legacy animation code out of the migration
warning and make blocked zoom an error in strict mode with these settings.

```json
{
  "plugins": ["@duxit/standard-rules"],
  "rules": {
    "duxit/no-legacy-animations": { "ignore": ["legacy/**"] },
    "duxit/no-zoom-lock": { "severity": "error" }
  }
}
```

Run `duxit test-rules` to verify every enabled example and
`duxit explain duxit/no-zoom-lock` to see the guidance for one rule.

## Unslop plugin

[`@duxit/unslop`](unslop.md) adds 14 errors, 22 warnings and ten visual review
questions for agents. Enable it explicitly in the plugins array.

## Angular plugin

The built-in plugin `@duxit/angular` (turn it on with `"plugins": ["@duxit/angular"]` in
`duxit.json`) has eight rules. Their prose, options and fixtures are in
[`crates/duxit-core/plugins/angular/`](../crates/duxit-core/plugins/angular/):
`duxit/no-px`, `duxit/no-legacy-control-flow`, `duxit/no-join-comma`,
`duxit/i18n-id-exists`, `duxit/no-menu-role-without-keys`, `duxit/hover-needs-fallback`,
`duxit/reduced-motion` and `duxit/no-restricted-import`. See `docs/phase-3.md`.

## duxit/syntax-error

A file has a syntax error, or it is not valid UTF-8. duxit could not fully parse it, so rules
may miss problems in it. One problem per template, `.ts` file or stylesheet.

Default severity: `warning`. Change it, or skip paths, in `duxit.json`:

```json
{ "rules": { "duxit/syntax-error": { "severity": "error", "ignore": ["legacy/**"] } } }
```

`"severity": "off"` turns it off. It can be baselined and ignored inline like any rule.

## duxit/invalid-ignore

A `duxit-ignore` comment is wrong:

- it has no reason (`<!-- duxit-ignore acme/x -->`): the comment does **not** apply, so the
  original problem is reported too;
- it names no rule;
- it names a rule that is not loaded (a typo, or a rule that was removed).

Severity: `error`. Every exception must say why, so people and agents can judge it. Write:

```html
<!-- duxit-ignore opticaal/no-native-checkbox: legacy compare toggle, ticket UI-123 -->
```

This rule cannot itself be ignored inline, and `duxit baseline` does not record it.
