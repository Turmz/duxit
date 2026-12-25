---
id: unslop/no-arbitrary-z-index
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
message: Choose a layer from the z-index scale
---
One-off values such as `z-[9999]` start a race between layers. Pick a step of the scale, or name the layer in a variable.

```check
builtin: unslop/no-arbitrary-z-index
```

```fail html
<div class="z-[9999]"></div>
```

```fail html
<div class="-z-[1]"></div>
```

```pass html
<div class="z-50"></div>
```

```pass html
<div class="z-[var(--z-menu)]"></div>
```
