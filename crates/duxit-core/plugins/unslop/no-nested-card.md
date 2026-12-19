---
id: unslop/no-nested-card
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
message: Use spacing to separate the inner content
---
Directly nesting card containers can obscure the grouping of content.

```check
builtin: unslop/no-nested-card
```

```fail html
<div class="card"><section class="card">News</section></div>
```

```pass html
<div class="card"></div><div class="card"></div>
```
