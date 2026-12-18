---
id: duxit/no-zoom-lock
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
---
People with low vision may need to enlarge text and controls. In viewport
metadata, omit `user-scalable=no` and allow at least 200% zoom.

```check
builtin: no-zoom-lock
```

```fail html
<meta name="viewport" content="width=device-width, user-scalable=no">
```

```fail html
<meta name="viewport" content="maximum-scale = 1.5">
```

```pass html
<meta name="viewport" content="width=device-width, initial-scale=1, maximum-scale=2">
```

```pass html
<meta name="description" content="maximum-scale=1">
```
