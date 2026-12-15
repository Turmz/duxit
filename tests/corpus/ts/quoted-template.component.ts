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
import &#123; A &#125; from 'a';
class Shown &#123;&#125;
</pre>`,
})
export class SnippetComponent {}
