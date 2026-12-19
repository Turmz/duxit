---
id: unslop/no-nested-card
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
message: Use spacing to separate the inner content
---
Directly nesting card containers can obscure the grouping of content.

```check
builtin: unslop/no-nested-card
```

```fail html
<div class="card"><section class="card">News</section></div>
```

```pass html
<div class="card"></div><div class="card"></div>
```

```fail html
<div class="card"><h2>News</h2>More<!-- note --><section class="card">Details</section></div>
```

```fail jsx
const panel = <Card><h2>News</h2><Card /></Card>;
```

```pass jsx
const panel = <Card><section><Card /></section></Card>;
```

```pass html
<div class="card"><section><div class="card">News</div></section></div>
```
