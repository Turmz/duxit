---
id: unslop/no-excessive-font-families
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Reuse an existing font family
options:
  maxFamilies: 2
---
Keep the set of primary font families small within each file.

```check
builtin: unslop/no-excessive-font-families
```

```fail html
<p class="font-sans">One</p><p class="font-serif">Two</p><p class="font-mono">Three</p>
```

```pass html
<span class="font-serif">Activity</span>
```
