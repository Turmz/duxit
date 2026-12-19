---
id: unslop/no-heading-shimmer
severity: error
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
message: Remove the shimmer from the heading
---
A shimmering heading distracts from the words.

```check
builtin: unslop/no-heading-shimmer
```

```fail html
<h1 class="animate-shimmer">News</h1>
```

```pass html
<h1>News</h1>
```
