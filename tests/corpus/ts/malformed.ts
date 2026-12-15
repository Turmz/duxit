import { Component } from '@angular/core';

@Component({
  selector: 'app-broken',
  template: `<p>ok</p>`,
})
export class BrokenComponent {
  value = ;
  method( {
    return 1;
  }
}
