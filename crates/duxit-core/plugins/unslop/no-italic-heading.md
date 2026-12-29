---
id: unslop/no-italic-heading
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
message: Consider an upright heading
---
Check that italics in headings serve the product typography.

```check
builtin: unslop/no-italic-heading
```

```fail html
<h2 class="italic">News</h2>
```

```pass html
<em class="italic">News</em>
```
