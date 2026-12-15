import { Component } from '@angular/core';

@Component({
  selector: 'app-consent',
  template: '<label class="consent"><input type="checkbox" [checked]="ok"> I agree</label>',
})
export class ConsentComponent {
  ok = false;
}

@Component({
  selector: 'app-snippet',
  template: `<pre class="code">
import { A } from 'a';
class Shown {}
</pre>`,
})
export class SnippetComponent {}
