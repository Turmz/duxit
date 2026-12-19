---
id: unslop/consistent-spacing
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Choose a spacing value on the configured scale
options:
  scale: [4, 8, 12, 16, 20, 24, 32, 40, 48, 64, 80, 96]
---
Shared spacing steps keep related items aligned. The scale uses CSS pixels.

```check
builtin: unslop/consistent-spacing
```

```fail css
.item { padding: 13px; }
```

```pass css
.item { padding: 0.5rem; }
```
