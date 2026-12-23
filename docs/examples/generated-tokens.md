---
id: team/known-token
severity: error
files: ["**/*.{scss,css,html,ts,js,tsx,jsx,vue,svelte}"]
options:
  prefix: "--app-"
  sources: ["dist/tokens.css"]
  readers: []
requires:
  - files: dist/tokens.css
    run: npm run build:tokens
---
Use a token defined in the generated palette. Keep `dist/tokens.css` in
`requires` if you add a parent template or script to `sources`. To flag
unknown assignments that nobody reads, set `readers` to the consuming
files, for example `["src/**/*.scss"]`.

```check
builtin: custom-property-defined
```

```file dist/tokens.css
:root { --app-ink: black; }
```

```fail scss
.card { color: var(--app-unknown); }
```

```pass scss
.card { --card-color: var(--app-ink); color: var(--card-color); }
```

```fail html
<p [style.color]="'var(--app-missing)'">Offline</p>
```

```pass ts
const ink = getComputedStyle(document.body).getPropertyValue("--app-ink");
```
