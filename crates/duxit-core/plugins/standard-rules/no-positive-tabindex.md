---
id: duxit/no-positive-tabindex
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
---
Positive tab indexes move controls ahead of the normal reading order. Put controls
in the order people should reach them. Use `tabindex="0"` for a custom tab stop
and `-1` for programmatic focus.

```check
builtin: no-positive-tabindex
```

```fail html
<button tabindex="2">Next</button>
```

```fail tsx
const page = <input tabIndex={1} />;
```

```pass html
<div tabindex="0"></div><span tabindex="-1"></span>
```

```pass tsx
const page = <input tabIndex={order} />;
```

```pass tsx
const dialog = <Dialog tabIndex={2} />;
```

```pass vue
<template><input :tabindex="order" /></template>
```
