---
id: unslop/no-gradient-text
severity: error
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Use a solid text color
---
A gradient can lose contrast against the background at one end.

```check
builtin: unslop/no-gradient-text
```

```fail html
<span class="bg-linear-to-r bg-clip-text text-transparent">Activity</span>
```

```pass html
<span class="bg-linear-to-r text-white">Activity</span>
```
