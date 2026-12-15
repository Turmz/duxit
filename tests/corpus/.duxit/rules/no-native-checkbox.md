---
id: opticaal/no-native-checkbox
severity: error
files: ["**/*.html", "**/*.ts"]
ignore: ["packages/ui/**"]
fix: none
message: Use `ui-checkbox`, `ui-radio-list` or `ui-switch`, not a native checkbox or radio.
---
Use `ui-checkbox` (or `ui-radio-list`, `ui-switch`), never a native checkbox or radio,
so styling and accessibility stay consistent across the app.

The UI library in `packages/ui` wraps the native inputs, so it is out of scope.

```check
template.element: input[type=checkbox], input[type=radio]
```

```fail
<input type="checkbox">
```

```fail
<label>Express <INPUT TYPE="Radio" name="shipping" /></label>
```

```fail ts
@Component({
  selector: 'app-consent',
  template: `<label><input type="checkbox" [checked]="ok"> I agree</label>`,
})
export class ConsentComponent {}
```

```fail ts
@Component({ selector: 'app-escaped', template: "<p>Terms\n</p><input type=\"radio\">" })
export class EscapedComponent {}
```

```fail
@let label = 'It\'s';
<input type="checkbox" [attr.aria-label]="label">
```

```pass
<ui-checkbox [(checked)]="remember" />
<input type="text" name="q">
<!-- <input type="checkbox"> in a comment is not an element -->
```

```pass
@if (a<b) {
  <textarea><input type="checkbox"></textarea>
}
```

```pass ts
@Component({ selector: 'app-search', template: '<input type="search">' })
export class SearchComponent {}
```
