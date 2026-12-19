---
id: unslop/no-breathing-glow
severity: error
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Remove the looping glow animation
---
An endlessly pulsing glow draws attention away from tasks.

```check
builtin: unslop/no-breathing-glow
```

```fail css
.item { animation: glow 2s infinite; }
```

```pass css
.item { animation: glow 200ms; }
```

```fail css
.item { animation-name: glow; animation-duration: 2s; animation-iteration-count: infinite; }
```

```fail css
.item { animation-name: spin, fade, glow; animation-iteration-count: infinite, 1; }
```

```pass css
.item { animation-name: glow, spin; animation-iteration-count: 1, infinite; }
```

```pass css
.item { animation: glow 2s infinite; animation-iteration-count: 1; }
```
