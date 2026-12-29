---
id: unslop/no-stretched-images
severity: error
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
message: Use object-contain or object-cover for the constrained image
---
Explicit object-fit fill can distort an image in a fixed box. Width and height alone do not prove distortion.

```check
builtin: unslop/no-stretched-images
```

```fail html
<img class="w-16 h-16 object-fill" alt="Profile">
```

```pass html
<img class="w-16 h-16 object-cover" alt="Profile">
```

```pass html
<img class="w-full h-auto object-fill" alt="Profile">
```
