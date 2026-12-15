import { Component, Input } from '@angular/core';
import { NgFor, NgIf } from '@angular/common';

interface Row {
  id: number;
  label: string;
}

@Component({
  selector: 'app-legacy-list',
  standalone: true,
  imports: [NgIf, NgFor],
  template: `<ul *ngIf="rows.length; else none">
  <li *ngFor="let row of rows; trackBy: byId">{{ row.label }}</li>
</ul>
<ng-template #none><p i18n="@@legacyNone">Nothing here.</p></ng-template>`,
})
export class LegacyListComponent {
  @Input() rows: Row[] = [];
  byId = (_: number, row: Row) => row.id;
}
