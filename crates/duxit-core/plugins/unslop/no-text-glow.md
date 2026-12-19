---
id: unslop/no-text-glow
severity: error
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Remove the glow and increase text contrast
---
A centered blurred text shadow softens letter edges.

```check
builtin: unslop/no-text-glow
```

```fail css
.item { text-shadow: 0 0 8px red; }
```

```pass css
.item { text-shadow: 0 1px 2px black; }
```
