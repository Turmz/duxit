---
id: duxit/no-menu-role-without-keys
severity: warning
files: ["**/*.html", "**/*.ts"]
---
`role="menu"`, `role="menuitem"` (and the other menu roles) and `aria-haspopup="menu"` (or
`"true"`, which means the same; bound as `[attr.role]` too)
promise the keyboard behavior of a menu: arrow keys move between items. Without key
handling, screen reader users hear "menu" but cannot use it as one. Handle `keydown` in the
template or the component, or use a plain list of buttons or links without menu roles.

duxit looks for a `(keydown...)` or `(keyup...)` binding in the template, or key handling
(`keydown`, `keyup`, `ArrowDown`, `ArrowUp`) in the component that uses the template.
For an external template, Duxit searches its folder and parent folders up to the
project root for TypeScript files whose `templateUrl` resolves to that template.

```check
builtin: menu-keys
```

```fail
<ul role="menu"><li role="menuitem">Edit</li></ul>
```

```fail
<button aria-haspopup="true">Open</button>
```

```fail
<ul [attr.role]="'menu'"><li>Edit</li></ul>
```

```file fixture.component.ts
@Component({ templateUrl: './fixture.html' })
export class Menu {
  @HostListener('keydown', ['$event']) onKey(e: KeyboardEvent) {}
}
```

```pass
<ul role="menu"><li role="menuitem">Edit</li></ul>
```

```pass ts
@Component({ template: '<ul role="menu" (keydown.arrowdown)="next()"><li role="menuitem">Edit</li></ul>' })
export class B {}
```
