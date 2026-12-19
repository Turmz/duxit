---
id: unslop/no-colored-shadow
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Try a neutral shadow
---
Strongly colored shadows can change the perceived surface color.

```check
builtin: unslop/no-colored-shadow
```

```fail html
<span class="shadow-red-500">Activity</span>
```

```pass html
<span class="shadow-slate-400">Activity</span>
```
