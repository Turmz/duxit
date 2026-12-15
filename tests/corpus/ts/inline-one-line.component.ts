import { Component } from '@angular/core';

@Component({ selector: 'app-dot', template: `<span class="dot" [class.dot--on]="on"></span>` })
export class DotComponent {
  on = false;
}
