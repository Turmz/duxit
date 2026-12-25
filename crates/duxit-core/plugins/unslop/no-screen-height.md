---
id: unslop/no-screen-height
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.scss", "**/*.css"]
message: Use `dvh` for a full-screen height
---
On a phone, `100vh` is taller than the visible page while the browser bar shows, so the bottom of the screen is cut off. `dvh` follows the visible height.

```check
builtin: unslop/no-screen-height
```

```fail html
<main class="flex h-screen"></main>
```

```pass html
<main class="h-dvh"></main>
```

```pass html
<main class="h-screen max-h-[100dvh]"></main>
```

```fail css
.app { height: 100vh; }
```

```pass css
.app { height: 100vh; height: 100dvh; }
```

```pass css
.app { min-height: 100vh; }
```
