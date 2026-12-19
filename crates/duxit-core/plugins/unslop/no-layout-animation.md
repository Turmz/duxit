---
id: unslop/no-layout-animation
severity: error
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Transition transform or opacity instead of layout properties
---
Transitions on layout properties can force layout on each frame.

```check
builtin: unslop/no-layout-animation
```

```fail css
.item { transition: opacity 1s, width 100ms; }
```

```pass css
.item { transition: transform 100ms; }
```

```fail css
@keyframes expand { from { width: 0; } to { width: 100%; } }
```

```pass css
@keyframes expand { from { transform: scaleX(0); } to { transform: scaleX(1); } }
```

```pass css
.item { transition: opacity /* width stays fixed */ 150ms; }
```

```fail css
.item { transition: width/**/150ms; }
```
