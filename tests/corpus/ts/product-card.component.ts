import { ChangeDetectionStrategy, Component, computed, input, output } from '@angular/core';
import { CurrencyPipe } from '@angular/common';
import type { Product } from '../models/product';

@Component({
  selector: 'app-product-card',
  standalone: true,
  imports: [CurrencyPipe],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <article class="product-card" [class.product-card--sale]="onSale()">
      <h3 class="product-card__name">{{ product().name }}</h3>
      @if (onSale()) {
        <span class="badge" i18n="@@saleBadge">Sale</span>
      }
      <p>{{ product().price | currency: 'EUR' }}</p>
      <button type="button" (click)="add.emit(product())">Add</button>
    </article>
  `,
  styleUrl: './product-card.component.scss',
})
export class ProductCardComponent {
  readonly product = input.required<Product>();
  readonly add = output<Product>();
  protected readonly onSale = computed(() => this.product().discount > 0);
}
