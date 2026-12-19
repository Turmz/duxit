---
id: unslop/no-colored-shadow
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Try a neutral shadow
---
Strongly colored shadows can change the perceived surface color. This checks blurred layers and leaves spread-only focus rings alone.

```check
builtin: unslop/no-colored-shadow
```

```fail html
<span class="shadow-lg shadow-red-500">Activity</span>
```

```pass html
<span class="shadow-slate-400">Activity</span>
```

```pass css
button:focus-visible { box-shadow: 0 0 0 3px #2563eb; }
```

```pass html
<button class="shadow-blue-500/50">Save</button>
```

```fail css
.tile { box-shadow: 0 0 0 3px #2563eb, 0 1px 5px red; }
```
