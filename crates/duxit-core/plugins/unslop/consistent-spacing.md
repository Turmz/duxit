---
id: unslop/consistent-spacing
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Choose a spacing value on the configured scale
options:
  scale: [2, 4, 6, 8, 10, 12, 14, 16, 20, 24, 28, 32, 36, 40, 44, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 208, 224, 240, 256, 288, 320, 384]
---
Shared spacing steps keep related items aligned. The scale uses CSS pixels.

```check
builtin: unslop/consistent-spacing
```

```fail css
.item { padding: 13px; }
```

```pass css
.item { padding: 0.5rem; }
```

```pass html
<button class="px-3 py-1.5 gap-2.5 mt-14 p-7">Save</button>
```
