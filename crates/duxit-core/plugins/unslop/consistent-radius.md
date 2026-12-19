---
id: unslop/consistent-radius
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Choose a radius on the configured scale
options:
  scale: [2, 4, 6, 8, 12, 16, 24]
---
Use a small radius scale for components. Circular and pill shapes are handled separately.

```check
builtin: unslop/consistent-radius
```

```fail html
<span class="rounded-[7px]">Activity</span>
```

```pass html
<span class="rounded-lg">Activity</span>
```
