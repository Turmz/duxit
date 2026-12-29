---
id: unslop/no-placeholder-links
severity: error
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
message: Supply a destination or use a button for an action
---
A placeholder destination provides no useful navigation.

```check
builtin: unslop/no-placeholder-links
```

```fail html
<a href="javascript:void(0)">Save</a>
```

```pass html
<a href="#results">Results</a>
```
