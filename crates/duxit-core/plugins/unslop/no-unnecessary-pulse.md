---
id: unslop/no-unnecessary-pulse
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Reserve pulsing for live status
---
Check whether pulsing actually communicates a live state.

```check
builtin: unslop/no-unnecessary-pulse
```

```fail html
<span class="animate-pulse">Activity</span>
```

```pass html
<span class="animate-none">Activity</span>
```
