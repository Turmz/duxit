---
id: unslop/no-breathing-glow
severity: error
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Remove the looping glow animation
---
An endlessly pulsing glow draws attention away from tasks.

```check
builtin: unslop/no-breathing-glow
```

```fail css
.item { animation: glow 2s infinite; }
```

```pass css
.item { animation: glow 200ms; }
```
