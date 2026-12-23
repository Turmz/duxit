---
id: project/no-native-checkbox
severity: error
files: ["**/*.html", "**/*.ts"]
fix: none
message: Use `ui-checkbox`, not a native checkbox.
---
Use `ui-checkbox` so styling and accessibility stay consistent.

```check
template.element: input[type=checkbox]
```

```fail
<input type="checkbox">
```

```pass
<ui-checkbox></ui-checkbox>
```
