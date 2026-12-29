---
id: unslop/no-excessive-pill
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
message: Reduce the number of pill labels
options:
  maxPills: 3
---
Repeated pill labels can make static text look interactive.

```check
builtin: unslop/no-excessive-pill
```

```fail html
<span class="rounded-full">A</span><span class="rounded-full">B</span><span class="rounded-full">C</span><span class="rounded-full">D</span>
```

```pass html
<span class="rounded-full">A</span>
```
