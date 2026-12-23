---
id: team/known-token
severity: error
files: ["**/*.scss", "**/*.css"]
options:
  prefix: "--app-"
  sources: ["dist/tokens.css"]
requires:
  - files: dist/tokens.css
    run: npm run build:tokens
---
Use a token defined in the generated palette.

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
