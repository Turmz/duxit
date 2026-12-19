---
id: duxit/no-hidden-tabstop
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
---
A control in the tab order needs a name and a role in the accessibility tree.
Remove `aria-hidden` from the control, or take it out of the tab order when
it is unavailable. This check looks at the element itself, not its ancestors.

```check
builtin: no-hidden-tabstop
```

```fail html
<a aria-hidden="true" href="/start">Start</a>
```

```fail jsx
const item = <div aria-hidden={true} tabIndex={0} />;
```

```pass html
<span aria-hidden="true">+</span>
```

```pass html
<button disabled aria-hidden="true">Next</button>
```

```pass html
<a href="/start" tabindex="-1" aria-hidden="true">Start</a>
```

```pass html
<input type="hidden" aria-hidden="true">
```

```pass jsx
const hidden = <a href="/news" aria-hidden={false}>News</a>;
```

```fail jsx
const next = <button disabled={false} aria-hidden={true}>Next</button>;
```

```fail tsx
const link = <a href="/" hidden={false} inert={false} aria-hidden="true">Home</a>;
```

```pass jsx
const next = <button disabled={true} aria-hidden={true}>Next</button>;
```

```pass jsx
const next = <button disabled="false" aria-hidden={true}>Next</button>;
```

```pass html
<button disabled="false" aria-hidden="true">Next</button>
```
