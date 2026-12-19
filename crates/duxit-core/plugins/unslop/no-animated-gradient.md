---
id: unslop/no-animated-gradient
severity: error
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Keep the gradient still
---
Continuous gradient motion competes with the content.

```check
builtin: unslop/no-animated-gradient
```

```fail css
.item { background: linear-gradient(red, blue); animation: gradient-shift 2s infinite; }
```

```pass css
.item { background: linear-gradient(red, blue); }
```

```pass css
.badge { background: linear-gradient(red, blue); animation: spin 1s infinite; }
```
