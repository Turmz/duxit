---
id: unslop/no-transition-all
severity: error
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: List only the properties that should transition
---
A catch-all transition can animate layout changes added later.

```check
builtin: unslop/no-transition-all
```

```fail css
.item { transition: all 200ms; }
```

```pass css
.item { transition: opacity 200ms; }
```
