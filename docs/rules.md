# Built-in rules

duxit reports these itself. Project rules live in rule files (`.duxit/rules/*.md`).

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
