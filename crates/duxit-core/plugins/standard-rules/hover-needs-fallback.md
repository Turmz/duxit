---
id: duxit/hover-needs-fallback
severity: warning
files: ["**/*.scss", "**/*.css", "**/*.vue", "**/*.svelte"]
options:
  properties: ["opacity", "visibility", "display"]
---
Touch screens have no hover. A control that only appears on `:hover` cannot be reached
there. When a `:hover` rule reveals something (sets `opacity`, `visibility` or `display`),
add a `@media (hover: none)` block that shows it without hover. A hover that only dims, such as
`opacity: 0.8`, is not reported unless the file also hides something with
`opacity: 0` (at most `0.1`).

Option `properties`: the properties that count as "reveal".

```check
builtin: hover-needs-fallback
```

```fail scss
.card__actions { opacity: 0; }
.card:hover .card__actions { opacity: 1; }
```

```pass scss
.card__actions { opacity: 0; }
.card:hover .card__actions { opacity: 1; }
@media (hover: none) { .card__actions { opacity: 1; } }
```

```pass scss
.link:hover { text-decoration: underline; }
```

```pass scss
.list:active::-webkit-scrollbar-thumb,
.list:is(:hover, :focus)::-webkit-scrollbar-thumb { visibility: visible; }
```

```fail scss
.list:hover::-webkit-scrollbar-thumb,
.list:hover .actions { visibility: visible; }
```

```fail scss
[data-example="::-webkit-scrollbar"]:hover .actions { visibility: visible; }
```

```fail scss
.list:hover::-webkit-scrollbar-thumb,
/* Same as ::-webkit-scrollbar above */
.list:hover .actions { visibility: visible; }
```

```pass scss
.button:hover { opacity: 0.8; }
.image:hover { opacity: 60% !important; }
```

```pass scss
.hint:hover { opacity: 0; }
```

```fail scss
.actions { opacity: 0; }
.card:hover .actions { opacity: 0.8; }
```

```fail css
.actions { opacity: 0.01; }
.card:hover .actions { opacity: 0.99; }
```

```pass css
@keyframes appear { from { opacity: 0; } }
.button:hover { opacity: 0.8; }
```
