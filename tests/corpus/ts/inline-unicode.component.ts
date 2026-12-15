import { Component } from '@angular/core';

// Kommentar med æøå før skabelonen — kolonner skal tælles i tegn.
const LABEL = 'Blåbær';

@Component({
  selector: 'app-fruit',
  template: `<p class="fruit">Æble · pære</p>
    <ul>
      @for (f of fruits; track f) { <li class="fruit__item">{{ f }} 🍎</li> }
    </ul>`,
})
export class FruitComponent {
  fruits = [LABEL, 'Æble'];
}
