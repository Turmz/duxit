---
id: unslop/no-excessive-divider
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
message: Consider separating sections with whitespace
options:
  maxDividers: 3
---
Repeated horizontal rules can compete with content.

```check
builtin: unslop/no-excessive-divider
```

```fail html
<hr><hr><hr><hr>
```

```pass html
<hr>
```
