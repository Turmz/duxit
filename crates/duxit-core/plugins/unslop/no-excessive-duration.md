---
id: unslop/no-excessive-duration
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Shorten the transition
options:
  maxMs: 500
---
Slow interface transitions can delay feedback. The limit uses milliseconds.

```check
builtin: unslop/no-excessive-duration
```

```fail css
.item { transition: opacity .8s; }
```

```pass css
.item { transition: opacity 150ms; }
```
