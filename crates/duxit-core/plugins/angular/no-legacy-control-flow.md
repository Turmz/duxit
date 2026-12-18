---
id: duxit/no-legacy-control-flow
severity: error
files: ["**/*.html", "**/*.ts"]
message: "Legacy structural directive; use @if, @for or @switch"
---
Use the built-in control flow (`@if`, `@for`, `@switch`), not `*ngIf`, `*ngFor` and
`ngSwitch`. The blocks need no imports, type-check better, and `@for` requires a `track`
expression, which avoids slow list updates.

```check
template.element: *[*ngIf], *[*ngFor], *[*ngSwitchCase], *[*ngSwitchDefault], *[[ngSwitch]], ng-template[[ngIf]], ng-template[[ngForOf]]
```

```fail
<li *ngFor="let item of items">{{ item.name }}</li>
```

```fail ts
@Component({ template: '<p *ngIf="ready">Ready</p>' })
export class A {}
```

```fail
<div [ngSwitch]="mode"><span *ngSwitchCase="'a'">A</span></div>
```

```pass
@if (ready) { <p>Ready</p> }
@for (item of items; track item.id) { <li>{{ item.name }}</li> }
```
