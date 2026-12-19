---
id: unslop/no-emoji-label
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
message: Use a consistent icon and a descriptive label
---
Emoji as interface icons vary across devices and can add noise for screen readers.

```check
builtin: unslop/no-emoji-label
```

```fail html
<button>🚀 Launch</button>
```

```pass html
<button>Launch</button>
```

```pass jsx
const panel = <div><button aria-label="Save" />🚀</div>;
```

```pass html
<button aria-label="Close">✕</button><label>★★★★☆</label><button>✓ →</button>
```
