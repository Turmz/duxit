---
id: unslop/no-uppercase-heading
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
message: Write the heading in sentence case
---
Long uppercase headings lose familiar word shapes.

```check
builtin: unslop/no-uppercase-heading
```

```fail html
<h1>DAILY ACTIVITY</h1>
```

```pass html
<h1>Daily activity</h1>
```
