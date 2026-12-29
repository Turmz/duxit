---
id: duxit/no-legacy-animations
severity: warning
files: ["**/*.ts", "**/*.js", "**/*.mjs", "**/*.cjs", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte"]
message: "Use CSS and animate.enter or animate.leave instead of the deprecated Angular animations package"
---
Angular deprecated its animations package in version 20.2. For new transitions,
use CSS with `animate.enter` and `animate.leave`. Projects that support older
Angular versions can turn this warning off.

```check
ts.import: @angular/animations
```

```fail ts
import { trigger } from '@angular/animations';
```

```pass ts
import { Component } from '@angular/core';
```
