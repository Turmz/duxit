---
id: unslop/no-ai-buzzwords
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
message: Describe a concrete benefit
options:
  phrases: ["unlock the power", "revolutionize your", "game-changing", "supercharge your", "seamlessly integrate"]
---
Generic marketing phrases obscure what the product does.

```check
builtin: unslop/no-ai-buzzwords
```

```fail html
<p>Unlock the power of AI</p>
```

```pass html
<p>Find duplicate invoices</p>
```
