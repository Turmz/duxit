---
id: unslop/consistent-control-height
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
message: Use a control height from the configured scale
options:
  scale: [20, 24, 28, 32, 36, 40, 44, 48, 56]
---
A common height scale helps controls align across forms.

```check
builtin: unslop/consistent-control-height
```

```fail html
<button class="h-[37px]">Save</button>
```

```pass html
<button class="h-10">Save</button>
```

```pass html
<button class="h-5">Save</button>
```
