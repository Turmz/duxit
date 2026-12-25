---
id: unslop/visible-focus
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
message: Replace the removed outline with a `focus-visible` style
---
A person who uses a keyboard needs to see which control has focus. This check reads the class list of the control. If a parent or your stylesheet shows the focus, turn the rule off or ignore the line.

```check
builtin: unslop/visible-focus
```

```fail html
<button class="outline-none">Save</button>
```

```fail jsx
const a = <input className="border focus:outline-none" />;
```

```pass html
<button class="outline-none focus-visible:ring-2">Save</button>
```

```pass html
<button class="border">Save</button>
```

```pass html
<div class="outline-none"></div>
```

```pass html
<button tabindex="-1" class="outline-none">Save</button>
```

```pass jsx
const a = <button tabIndex={-1} className="outline-none">x</button>;
```

```pass vue
<template><button :tabindex="-1" class="outline-none">x</button></template>
```

```pass html
<button [attr.tabindex]="-1" class="outline-none">x</button>
```

```pass html
<button class="disabled:outline-none hover:outline-none">x</button>
```

```pass html
<button class="outline-none {{ ring }}">x</button>
```

```pass vue
<template><button class="outline-none" :class="{ 'focus-visible:ring-2': on }">x</button></template>
```
