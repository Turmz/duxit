---
id: unslop/no-tracked-uppercase
severity: error
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Use sentence case and normal tracking
---
Extra spacing makes uppercase labels wider and harder to scan.

```check
builtin: unslop/no-tracked-uppercase
```

```fail html
<span class="uppercase tracking-wider">Activity</span>
```

```pass html
<span class="tracking-wider">Activity</span>
```
