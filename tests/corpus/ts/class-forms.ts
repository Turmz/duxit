import 'zone.js'
import { Component, HostBinding, Input } from "@angular/core"
import type { Product } from './models'

export namespace Widgets {
  export class Inner {
    size = 1;
  }
}

export default class DefaultWidget {
  @Input() @HostBinding('attr.title') title = '';
  product?: Product;
}

declare class AmbientWidget {}

export const Expr = class ExprWidget {};

@Component({ selector: 'app-forms', templateUrl: "./forms.component.html" })
export class FormsComponent {}
