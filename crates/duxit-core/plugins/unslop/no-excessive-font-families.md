---
id: unslop/no-excessive-font-families
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Reuse an existing font family
options:
  maxFamilies: 2
---
Keep the set of primary font families small within each file.

```check
builtin: unslop/no-excessive-font-families
```

```fail html
<p class="font-sans">One</p><p class="font-serif">Two</p><p class="font-mono">Three</p>
```

```pass html
<span class="font-serif">Activity</span>
```

```fail html
<p class="font-[Inter]">A</p><p class="font-[Georgia]">B</p><p class="font-[Roboto]">C</p>
```

```pass css
body { font-family: Inter } code { font-family: "JetBrains Mono" } button { font-family: inherit } pre { font-family: monospace } aside { font-family: system-ui }
```

```pass css
@font-face { font-family: Inter; src: url(demo.woff2); } p { font-family: A; } a { font-family: B; }
```

```fail css
.a { font-family: "Demo/*1*/"; }
.b { font-family: "Demo/*2*/"; }
.c { font-family: "Demo/*3*/"; }
```
