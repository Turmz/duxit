---
id: duxit/i18n-attribute-exists
severity: warning
files: ["**/*.html", "**/*.ts"]
---
An Angular `i18n-title` marker translates the matching `title` on the same
element. Add the source attribute or remove the stale translation marker.
The wording and translation ID are up to your project.

```check
builtin: i18n-attribute-exists
```

```fail html
<button i18n-title="@@save">Save</button>
```

```fail ts
@Component({template: '<input i18n-placeholder>'}) export class Search {}
```

```pass html
<input placeholder="Search" i18n-placeholder>
```

```pass html
<button [title]="label" i18n-title>Save</button>
```

```pass html
<p i18n>Welcome</p>
```
