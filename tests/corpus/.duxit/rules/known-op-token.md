---
id: opticaal/known-op-token
severity: error
files: ["**/*.scss", "**/*.css"]
options:
  prefix: "--op-"
  sources: ["scss/tokens/**/*.scss"]
---
Every `--op-*` custom property must be a design token: defined in the generated token
files, or in a file the stylesheet imports. A typo or a removed token gives no build
error; the browser just drops the value.

Options: `prefix` (the token prefix) and `sources` (globs of the token files).

```check
builtin: custom-property-defined
```

```file scss/tokens/_colors.scss
:root { --op-color-primary: #1f6feb; --op-space-#{$i}: 1rem; }
```

```fail scss
.card { color: var(--op-color-primery); }
```

```pass scss
.card { color: var(--op-color-primary); padding: var(--op-space-2); }
```

```pass scss
:root { --op-local: 1rem; }
.card { color: var(--op-local, var(--other)); }
```
