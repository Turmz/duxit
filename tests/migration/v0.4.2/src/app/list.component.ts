import { Component } from '@angular/core';

@Component({ selector: 'app-list', templateUrl: './list.component.html' })
export class ListComponent {
  items = [{ name: 'a' }];
  tags = ['a', 'b'];
  label() { return this.tags.join(', '); }
}
