---
id: unslop/consistent-radius
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Choose a radius on the configured scale
options:
  scale: [2, 4, 6, 8, 12, 16, 24]
---
Use a small radius scale for components. Percentages and radii of 32px or more are skipped as potential circles and pills.

```check
builtin: unslop/consistent-radius
```

```fail html
<span class="rounded-[7px]">Activity</span>
```

```pass html
<span class="rounded-lg">Activity</span>
```

```pass css
.chip { border-radius: 50px; } .circle { border-radius: 50%; }
```

```pass html
<span class="rounded-[100px]">Active</span>
```
