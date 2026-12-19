---
id: unslop/no-neon-border
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Use a quieter border
---
Saturated glowing outlines can compete with focus indicators.

```check
builtin: unslop/no-neon-border
```

```fail html
<span class="border-fuchsia-500 shadow-fuchsia-500 shadow-lg">Activity</span>
```

```pass html
<span class="border-fuchsia-500">Activity</span>
```
