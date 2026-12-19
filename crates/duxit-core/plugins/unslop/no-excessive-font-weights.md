---
id: unslop/no-excessive-font-weights
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Reuse an existing font weight
options:
  maxWeights: 2
---
A small set of weights makes emphasis predictable within a file.

```check
builtin: unslop/no-excessive-font-weights
```

```fail html
<p class="font-normal">One</p><p class="font-medium">Two</p><p class="font-semibold">Three</p>
```

```pass html
<span class="font-medium">Activity</span>
```
