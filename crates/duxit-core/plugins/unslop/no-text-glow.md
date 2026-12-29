---
id: unslop/no-text-glow
severity: error
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Remove the glow and increase text contrast
---
Centered colored shadows soften letter edges. Neutral contrast halos are allowed.

```check
builtin: unslop/no-text-glow
```

```fail css
.item { text-shadow: 0 0 8px red; }
```

```pass css
.item { text-shadow: 0 1px 2px black; }
```

```pass css
.hero { text-shadow: 0 0 2px rgba(0,0,0,.6); } .title { text-shadow: 0 0 3px #000; }
```
