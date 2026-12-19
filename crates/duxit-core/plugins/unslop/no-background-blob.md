---
id: unslop/no-background-blob
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
message: Remove the decorative blurred circle
---
Large blurred decorative circles rarely convey information.

```check
builtin: unslop/no-background-blob
```

```fail html
<span class="absolute rounded-full blur-3xl bg-blue-400">Activity</span>
```

```pass html
<span class="rounded-full bg-blue-400">Activity</span>
```
