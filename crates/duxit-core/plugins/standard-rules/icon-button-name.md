---
id: duxit/icon-button-name
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
---
A button that has only an icon needs a name, such as `aria-label="Close"`. Without one,
a screen reader says only "button". The check knows `svg`, `i` and elements with "icon"
in their name. Any text, expression or other element counts as a possible name.

```check
builtin: icon-button-name
```

```fail html
<button><svg viewBox="0 0 8 8"><path d="M0 0" /></svg></button>
```

```fail html
<button type="button"><mat-icon>close</mat-icon></button>
```

```pass html
<button aria-label="Close"><svg></svg></button>
```

```pass html
<button><svg><title>Close</title></svg></button>
```

```pass html
<button><i class="x"></i> Close</button>
```

```pass html
<button [attr.aria-label]="label"><mat-icon>close</mat-icon></button>
```

```pass html
<button></button>
```

```fail jsx
const a = <button onClick={close}><XIcon size={12} /></button>;
```

```pass jsx
const a = <button {...props}><XIcon /></button>;
```

```pass jsx
const a = <button><XIcon />{label}</button>;
```

```pass jsx
const a = <button><XIcon aria-label="Close" /></button>;
```

```fail vue
<template><button @click="close"><IconClose /></button></template>
```

```fail svelte
<button onclick={close}><Icon icon={mdiClose} /></button>
```

```pass html
<button><i>Save</i></button>
```

```fail html
<button><i class="material-icons">close</i></button>
```

```pass html
<button><mat-icon><span class="sr-only">Close</span></mat-icon></button>
```

```fail html
<button><mat-icon>{{ icon }}</mat-icon></button>
```

```pass jsx
const a = <button><Icon>{label}</Icon></button>;
```

```pass jsx
const a = <button><IconWithText text="Save" /></button>;
```

```pass jsx
const a = <button><LexiconEntry /></button>;
```

```fail jsx
const a = <button style={{ ...s }}><XIcon /></button>;
```

```pass html
<button><svg><svg></svg></svg> Close</button>
```

```fail html
<button><mat-icon>close</mat-icon
></button>
```

```pass html
<button [ariaLabel]="label"><mat-icon>close</mat-icon></button>
```
