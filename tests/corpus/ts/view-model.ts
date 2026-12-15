import { Injectable, computed, inject } from '@angular/core';
import { Router } from '@angular/router';
import { trigger, transition, style, animate } from '@angular/animations';
import { OrderService } from '../services/order.service';

export const fadeIn = trigger('fadeIn', [
  transition(':enter', [style({ opacity: 0 }), animate('150ms ease-out', style({ opacity: 1 }))]),
]);

@Injectable()
export class OrdersViewModel {
  private readonly router = inject(Router);
  private readonly orders = inject(OrderService);
  readonly labels = computed(() => this.orders.list().map((o) => o.label).join(', '));

  open(id: string): void {
    void this.router.navigate(['/orders', id]);
  }
}
