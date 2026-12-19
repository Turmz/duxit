---
id: unslop/no-excessive-shadow
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Reduce the number of shadow layers
options:
  maxLayers: 2
---
Stacked shadows add visual weight. Keep the elevation scale simple.

```check
builtin: unslop/no-excessive-shadow
```

```fail css
.item { box-shadow: 0 1px red, 0 2px blue, 0 3px green; }
```

```pass css
.item { box-shadow: 0 1px rgba(0,0,0,.2); }
```
