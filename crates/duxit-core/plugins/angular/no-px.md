---
id: duxit/no-px
severity: error
files: ["**/*.scss", "**/*.css", "**/*.vue", "**/*.svelte"]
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
`border: 2px solid` passes and `gap: 2px` does not. A shorthand covers its longhands, such as
`border-top-width`, but not `border-radius`, `border-spacing` or `outline-offset`. Name those
to allow them. `base` is the root font size in px; the safe fix (`duxit check --fix`) turns
`24px` into `1.5rem` (and `0px` into `0rem`) with it. The fix runs only where `rem` means
the same thing, and only when the rem value is exact in six decimals. duxit reports but does not fix px:

- in `@media` queries, and in the `font-size` of `html` or `:root`, where `rem` is the
  browser's initial size, not the root size;
- in Sass arithmetic (`$gap + 8px`), whose units must match;
- in Sass or unknown functions (`math.div(8px, 2)`, `rem(4px)`).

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
