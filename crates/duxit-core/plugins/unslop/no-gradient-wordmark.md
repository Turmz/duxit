---
id: unslop/no-gradient-wordmark
severity: error
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
message: Use a flat wordmark
---
A wordmark identified by its class should remain recognizable in one color.

```check
builtin: unslop/no-gradient-wordmark
```

```fail html
<span class="wordmark bg-gradient-to-r">Activity</span>
```

```pass html
<span class="wordmark bg-black">Activity</span>
```
