---
id: unslop/no-floating-decoration
severity: error
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
message: Remove the floating animation from decoration
---
Repeated movement of decorative elements competes with navigation.

```check
builtin: unslop/no-floating-decoration
```

```fail html
<span aria-hidden="true" class="animate-float"></span>
```

```pass html
<span class="animate-float"></span>
```
