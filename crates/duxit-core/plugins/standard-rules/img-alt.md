---
id: duxit/img-alt
severity: warning
files: ["**/*.html", "**/*.ts", "**/*.jsx", "**/*.tsx", "**/*.vue", "**/*.svelte", "**/*.js", "**/*.mjs", "**/*.cjs"]
---
Describe the image in `alt`, or write `alt=""` when it is only decoration. Without
`alt`, a screen reader can read the file name aloud. A tag with spread attributes is
skipped.

```check
builtin: img-alt
```

```fail html
<img src="team.png">
```

```pass html
<img src="team.png" alt="The team in Tórshavn">
```

```pass html
<img src="line.png" alt="">
```

```pass html
<img [src]="photo" [attr.alt]="name">
```

```pass vue
<template><img :src="photo" :alt="name"></template>
```

```pass svelte
<img {src} {alt}>
```

```pass jsx
const a = <img {...props} />;
```

```fail jsx
const a = <img src={photo} className="round" />;
```

```pass jsx
const a = <Img src={photo} />;
```

```fail jsx
const a = <img src={x} style={{ ...s, width: 2 }} />;
```

```pass html
<img src="a.png" [ariaLabel]="label">
```
