import { Component } from '@angular/core';

@Component({
  selector: 'app-a',
  template: `<header class="a">A</header>`,
})
export class AComponent {}

@Component({
  selector: 'app-b',
  template: `
    <footer class="b">
      @defer (on idle) { <app-a /> } @placeholder { <span>…</span> }
    </footer>
  `,
})
export class BComponent {}
