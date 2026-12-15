import { Component, inject, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import { CartStore } from '../state/cart.store';
import { CartLineComponent } from './cart-line.component';

@Component({
  selector: 'app-cart-page',
  imports: [RouterLink, CartLineComponent],
  templateUrl: './cart-page.component.html',
  styleUrls: ['./cart-page.component.scss'],
})
export class CartPageComponent {
  private readonly store = inject(CartStore);
  protected readonly items = this.store.items;
  protected readonly busy = signal(false);

  removeItem(id: string): void {
    this.busy.set(true);
    this.store.remove(id).finally(() => this.busy.set(false));
  }
}
