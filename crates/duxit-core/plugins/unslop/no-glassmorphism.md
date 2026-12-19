---
id: unslop/no-glassmorphism
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Consider an opaque surface
---
Text over a blurred background may lose contrast as content scrolls.

```check
builtin: unslop/no-glassmorphism
```

```fail html
<span class="backdrop-blur-md bg-white/40">Activity</span>
```

```pass html
<span class="bg-white">Activity</span>
```
