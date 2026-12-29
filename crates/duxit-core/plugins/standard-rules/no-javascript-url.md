---
id: duxit/no-javascript-url
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
---
A link should have a destination that works with keyboard navigation, bookmarks
and opening a new tab. Use a button with an event handler for an action.
This check covers literal links only.

```check
builtin: no-javascript-url
```

```fail html
<a href="javascript:void(0)">Save</a>
```

```fail jsx
const link = <a href={"JavaScript:void(0)"}>Save</a>;
```

```pass html
<a href="/help">Help</a>
```

```pass html
<button type="button">Save</button>
```
