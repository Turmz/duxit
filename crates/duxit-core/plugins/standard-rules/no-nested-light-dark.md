---
id: duxit/no-nested-light-dark
severity: warning
files: ["**/*.css", "**/*.scss", "**/*.vue", "**/*.svelte"]
---
Inside `light-dark()`, the browser already selected a color scheme for the
outer call. A nested call can leave a color unreachable. Use a single pair
of colors. Duxit also checks a direct `var()` reference
when the stylesheet has exactly one definition, it starts with `light-dark()`,
and it appears in the same declaration block as the reference.
Check the cascade before changing it. The rule does not infer contrast.

```check
builtin: no-nested-light-dark
```

```fail css
p { color: light-dark(black, light-dark(blue, white)); }
```

```fail scss
a { color: light-dark(light-dark(red, blue), white); }
```

```pass css
p { color: light-dark(var(--ink), white); }
```

```pass scss
b { content: "light-dark(light-dark(red, blue), white)"; }
```

```fail css
p { color: light-dark(color-mix(in srgb, light-dark(red, blue), white), black); }
```

```fail css
p { color: light-dark(var(--ink), white); --ink: light-dark(black, silver); }
```

```pass css
.theme { --ink: light-dark(red, blue); }
.card { color: light-dark(var(--ink, green), white); }
```

```pass css
p { color: light-dark(var(--ink), white); }
:root { --ink: light-dark(black, silver); }
```

```pass css
:root { --ink: light-dark(black, silver); }
p { color: var(--ink); }
```

```pass css
:root { --ink: light-dark(black, silver); }
p { --ink: navy; color: light-dark(var(--ink), white); }
```
