---
id: duxit/reduced-motion
severity: warning
files: ["**/*.scss", "**/*.css", "**/*.vue", "**/*.svelte"]
---
Some people get dizzy or ill from motion on screen and ask their system for less of it. A
stylesheet with `transition` or `animation` must also have a
`@media (prefers-reduced-motion: reduce)` block that turns the motion off or down.

duxit reports the first `transition` or `animation` in a file without such a block.

```check
builtin: reduced-motion
```

```fail scss
.drawer { transition: transform 250ms ease; }
```

```pass scss
.drawer { transition: transform 250ms ease; }
@media (prefers-reduced-motion: reduce) { .drawer { transition: none; } }
```

```pass scss
.drawer { transition: none; }
```

```pass scss
.spinner--idle { animation-play-state: paused !important; }
.plain { transition: none !important; }
```

```fail scss
.spinner { animation-play-state: running; }
```
