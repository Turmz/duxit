---
id: unslop/no-decorative-sparkles
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
message: Remove the decorative sparkle
---
Decorative sparkles in interface copy add noise.

```check
builtin: unslop/no-decorative-sparkles
```

```fail html
<span>New ✨</span>
```

```pass html
<span>New</span>
```
