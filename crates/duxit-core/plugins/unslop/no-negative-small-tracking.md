---
id: unslop/no-negative-small-tracking
severity: error
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Restore normal spacing on small text
options:
  maxSize: 14
---
Small type needs room between letters for legibility.

```check
builtin: unslop/no-negative-small-tracking
```

```fail html
<span class="text-xs tracking-tight">Activity</span>
```

```pass html
<span class="text-3xl tracking-tight">Activity</span>
```

```fail html
<span class="text-sm text-[#fff] tracking-tight">Read</span>
```

```fail html
<span class="text-[#fff] text-sm tracking-tight">Read</span>
```
