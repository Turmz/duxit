---
id: duxit/no-px
severity: error
files: ["**/*.scss", "**/*.css"]
fix: safe
options:
  allow: []
  base: 16
---
Use `rem`, not `px`, for sizes in styles. `rem` follows the user's font size setting, so
text and spacing grow together when someone zooms text for readability.

Options: `allow` lists values that may stay in px (for example `["1px"]` for hairline
borders). `base` is the root font size in px; the safe fix (`duxit check --fix`) turns
`24px` into `1.5rem` with it. The fix only runs in declarations, and only when the rem
value is exact. In `@media` queries `rem` ignores the root font size, so duxit reports but
does not fix them there.

```check
builtin: no-px
```

```fail scss
.card { padding: 24px; }
```

```fail scss
@media (min-width: 768px) { .card { padding: 1.5rem; } }
```

```pass scss
.card { padding: 1.5rem; border-width: 0.0625rem; }
```
