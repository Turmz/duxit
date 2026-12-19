---
id: unslop/no-heavy-type
severity: error
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Reduce the font weight to the configured maximum or below
options:
  maxWeight: 600
---
Reserve emphasis for a few elements. Use size and spacing to establish hierarchy.

```check
builtin: unslop/no-heavy-type
```

```fail html
<span class="font-black">Activity</span>
```

```pass html
<span class="font-semibold">Activity</span>
```

```pass html
<p class="{{ active ? 'label font-bold prominent' : '' }}">News</p>
```

```pass css
@font-face { font-family: Demo; src: url(demo-bold.woff2); font-weight: 700; }
```

```fail css
.title { font-weight: /* emphasis */ 700; }
```
