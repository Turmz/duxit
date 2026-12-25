---
id: duxit/click-needs-button
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
---
Use a `<button>` for a click target, or a link for a new page. A keyboard cannot reach a
`div` or `span`, and a screen reader does not say that it does something. The check skips
an element that has a `role`, a `tabindex` or a key handler, is in or around another
control, or is a backdrop.

```check
builtin: click-needs-button
```

```fail html
<div (click)="open()">Open</div>
```

```pass html
<button (click)="open()">Open</button>
```

```pass html
<div role="button" tabindex="0" (click)="open()" (keydown.enter)="open()">Open</div>
```

```pass html
<div class="dialog-backdrop" (click)="close()"></div>
```

```pass html
<li (click)="open()"><a href="/item">Item</a></li>
```

```pass html
<button><span (click)="open()">Open</span></button>
```

```fail vue
<template><span class="tab" @click="select(tab)">Tab</span></template>
```

```pass vue
<template><div @click.stop><slot /></div></template>
```

```pass vue
<template><div @click.self="close"><slot /></div></template>
```

```pass vue
<template><div @click.middle="closeTab">Tab</div></template>
```

```fail svelte
<div on:click={open}>Open</div>
```

```pass svelte
<div on:click|stopPropagation><slot /></div>
```

```fail jsx
const a = <div onClick={open}>Open</div>;
```

```pass jsx
const a = <Card onClick={open}>Open</Card>;
```

```pass jsx
const a = <div {...props} onClick={open}>Open</div>;
```
