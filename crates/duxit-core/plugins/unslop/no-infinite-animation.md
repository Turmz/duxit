---
id: unslop/no-infinite-animation
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Limit the animation to a finite number of cycles
---
Endless motion can distract users even after the initial interaction.

```check
builtin: unslop/no-infinite-animation
```

```fail css
.item { animation: spin 1s infinite; }
```

```pass css
.item { animation: spin 1s 2; }
```
