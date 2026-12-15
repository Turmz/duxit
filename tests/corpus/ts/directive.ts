import { Directive, ElementRef, effect, inject, input } from '@angular/core';

@Directive({
  selector: '[appAutofocus]',
  standalone: true,
})
export class AutofocusDirective {
  readonly appAutofocus = input<boolean, '' | boolean>(true, {
    transform: (v: '' | boolean) => v === '' || v,
  });
  private readonly el = inject<ElementRef<HTMLElement>>(ElementRef);

  constructor() {
    effect(() => {
      if (this.appAutofocus()) this.el.nativeElement.focus();
    });
  }
}
