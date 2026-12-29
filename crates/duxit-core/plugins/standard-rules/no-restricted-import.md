---
id: duxit/no-restricted-import
severity: error
files: ["**/*.ts", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte"]
options:
  paths: []
---
Some modules do not belong in some files: for example `@angular/animations` or
`@angular/router` in view models, which must stay plain and easy to test. This rule bans
the imports listed in the option `paths`. Set it, and narrow the files with `ignore`, in
`duxit.json`.

Each entry of `paths` is a module specifier (`"@angular/router"`, which also bans its
subpaths), or `{ "name": "...", "message": "what to use instead" }`.

```check
builtin: restricted-import
```

```file duxit.json
{ "rules": { "duxit/no-restricted-import": { "paths": [{ "name": "@angular/router", "message": "pass data in from the component" }] } } }
```

```fail ts
import { Router } from '@angular/router';
export class CartViewModel { constructor(private router: Router) {} }
```

```pass ts
import { computed, signal } from '@angular/core';
export class CartViewModel { readonly count = signal(0); readonly empty = computed(() => this.count() === 0); }
```

```fail cjs
const router = require('@angular/router');
```
