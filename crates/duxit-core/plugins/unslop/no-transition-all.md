---
id: unslop/no-transition-all
severity: error
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: List only the properties that should transition
---
A catch-all transition can animate layout changes added later. Omitting the property in a transition shorthand also selects all properties.

```check
builtin: unslop/no-transition-all
```

```fail css
.item { transition: all 200ms; }
```

```pass css
.item { transition: opacity 200ms; }
```

```fail css
.item { transition: 200ms ease; }
```

```fail css
.item { transition: opacity .1s, 250ms cubic-bezier(0, .1, .2, 1); }
```

```pass css
.item { transition: opacity 200ms steps(2, end), transform 1s; }
```

```pass css
.item { transition: var(--transition); transition-property: opacity; }
```

```pass css
.item { transition: 200ms ease; transition-property: opacity; }
```
