import { Component, EventEmitter, Input, Output, ViewChild, ElementRef, NgModule } from '@angular/core';
import { CommonModule } from '@angular/common';

@Component({
  selector: 'app-old-dialog',
  templateUrl: './old-dialog.component.html',
})
export class OldDialogComponent {
  @Input() title = '';
  @Input({ required: true }) id!: string;
  @Output() closed = new EventEmitter<void>();
  @ViewChild('panel', { static: true }) panel?: ElementRef<HTMLDivElement>;
}

@NgModule({
  declarations: [OldDialogComponent],
  imports: [CommonModule],
  exports: [OldDialogComponent],
})
export class OldDialogModule {}
