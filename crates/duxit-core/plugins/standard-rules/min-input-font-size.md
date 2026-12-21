---
id: duxit/min-input-font-size
severity: warning
fix: patch
files: ["**/*.css", "**/*.scss", "**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
---
Safari on iPhones can zoom in automatically when a field with text smaller
than 16 CSS pixels receives focus. Use at least `1rem` with the default 16px
root size. Keep pinch zoom available for people who need it.

Duxit checks literal px and rem sizes on input, textarea and select selectors,
inline styles, static JSX fontSize values, and unprefixed Tailwind text-xs,
text-sm and arbitrary sizes. It assumes the default Tailwind sizes and root
font size. It cannot infer computed styles, custom themes or class-only CSS
selectors. Check the rendered size on an iPhone when those affect the field.

The `1rem` preview assumes a 16px root. Duxit skips it when the same file
sets a font size on `html` or `:root`. Check the computed size in context. A
larger font can change the layout. Check that the text still fits.

```check
builtin: min-input-font-size
```

```fail css
form input[type="email"]:focus { font-size: 15.9px; }
```

```fail scss
.card { label, textarea { font-size: .875rem !important; } }
```

```fail html
<select style="font-size: 14px"><option>A</option></select>
```

```fail tsx
const field = <input style={{fontSize: 14}} />;
```

```fail jsx
const field = <textarea className="w-full text-sm md:text-base" />;
```

```fail vue
<template><input class="text-[0.9rem]"></template>
```

```fail svelte
<input type="search">
<style>input { font-size: 15px; }</style>
```

```pass css
input { font-size: 16px; }
textarea { font-size: 1rem; }
select { font-size: 1.125rem; }
```

```pass css
input + label, input::placeholder, input[type=checkbox], .input { font-size: 12px; }
```

```pass css
input { font-size: 14px; font-size: 1rem; }
textarea { font-size: var(--field-size); }
```

```pass html
<input type="radio" class="text-xs">
<input class="text-base sm:text-sm">
<input class="text-sm" style="font-size: 16px">
```

```pass jsx
const field = <input style={{fontSize: size}} />;
```
