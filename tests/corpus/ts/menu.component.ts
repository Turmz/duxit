import { Component, ElementRef, HostListener, signal, viewChildren } from '@angular/core';

@Component({
  selector: 'app-menu',
  host: { class: 'app-menu', '(document:click)': 'close()' },
  template: `
<button type="button" aria-haspopup="menu" (click)="toggle($event)">Menu</button>
@if (open()) {
  <div role="menu">
    @for (item of items; track item) {
      <a role="menuitem" #entry tabindex="-1" (click)="pick(item)">{{ item }}</a>
    }
  </div>
}
`,
})
export class MenuComponent {
  readonly open = signal(false);
  readonly entries = viewChildren<ElementRef<HTMLElement>>('entry');
  items = ['Profile', 'Settings'];

  @HostListener('keydown.escape')
  close(): void {
    this.open.set(false);
  }

  toggle(event: MouseEvent): void {
    event.stopPropagation();
    this.open.update((v) => !v);
  }

  pick(item: string): void {
    console.log(item);
  }
}
