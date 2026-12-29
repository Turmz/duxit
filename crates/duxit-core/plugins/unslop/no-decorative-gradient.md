---
id: unslop/no-decorative-gradient
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Consider a flat background
---
A background gradient should help communicate the material or data.

```check
builtin: unslop/no-decorative-gradient
```

```fail html
<span class="bg-linear-to-r">Activity</span>
```

```pass html
<span class="bg-blue-100">Activity</span>
```
