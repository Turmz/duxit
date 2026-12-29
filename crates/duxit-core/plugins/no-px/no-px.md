---
id: duxit/no-px
severity: error
files: ["**/*.scss", "**/*.css", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.jsx", "**/*.ts", "**/*.tsx"]
# Tests assert on px values; they style nothing.
ignore: ["**/*.spec.*", "**/*.test.*"]
fix: safe
options:
  allow: []
  allowProperties: []
  base: 16
---
Use `rem`, not `px`, for sizes in styles. `rem` follows the user's font size setting, so
text and spacing grow together when someone zooms text for readability.

Options: `allow` lists values that may stay in px everywhere (for example `["1px"]`).
`allowProperties` lists properties that may use any px value: with `["border", "outline"]`,
`border: 2px solid` passes and `gap: 2px` does not. A shorthand covers its longhands: `border` and
`border-width` cover `border-top-width`, `gap` covers `row-gap`, and `font` covers `line-height`. `border` does not cover
`border-radius`, `border-spacing` or `border-image`, and `outline` does not cover
`outline-offset`. Name those to allow them. `base` is the root font size in px; the safe fix (`duxit check --fix`) turns
`24px` into `1.5rem` (and `0px` into `0rem`) with it. The fix runs only where `rem` means
the same thing, and only when the rem value is exact in six decimals. duxit reports but does not fix px:

- in `@media` queries, and in the `font-size` of `html` or `:root`, where `rem` is the
  browser's initial size, not the root size;
- in Sass arithmetic (`$gap + 8px`), whose units must match;
- in Sass or unknown functions (`math.div(8px, 2)`, `rem(4px)`);
- in scripts, which can read the value back as px.

In scripts, only inline styles count: the value of a `style` key or JSX attribute (a string or
an object), and values set with `el.style.margin = …`, `el.style.cssText = …`,
`el.style.setProperty(…)`, `Object.assign(el.style, …)` or `el.setAttribute("style", …)`. Both
sides of a condition (`ok ? "4px" : "8px"`) count. Other strings with `px`, keys that take no
length in CSS, and numbers from variables such as `${size}px`, are not reported.

```check
builtin: no-px
```

```fail scss
.card { padding: 24px; }
```

```fail scss
@media (min-width: 768px) { .card { padding: 1.5rem; } }
```

```fail scss
.card { width: calc(100% - 0px); margin: $gap + 8px; }
```

```pass scss
.card { padding: 1.5rem; border-width: 0.0625rem; }
```

```fail js
el("div", { style: "margin-top:12px" });
```

```fail js
node.style.marginTop = "12px";
```

```pass js
el("div", { style: "margin-top:0.75rem", title: "12px" });
node.style.width = `${width}px`;
```
