import { Injectable, computed, signal } from '@angular/core';
import type { Signal, WritableSignal } from '@angular/core';
import { HttpClient } from '@angular/common/http';
import { inject } from '@angular/core';
import { firstValueFrom } from 'rxjs';
import type { CartLine } from '../models/cart-line';

export interface CartState<TLine extends { id: string } = CartLine> {
  lines: readonly TLine[];
  updatedAt: Date | null;
}

@Injectable({ providedIn: 'root' })
export class CartStore {
  private readonly http = inject(HttpClient);
  private readonly state: WritableSignal<CartState> = signal({ lines: [], updatedAt: null });
  readonly items: Signal<readonly CartLine[]> = computed(() => this.state().lines);
  readonly total = computed(() => this.items().reduce((sum, l) => sum + l.price * l.qty, 0));

  async remove(id: string): Promise<void> {
    await firstValueFrom(this.http.delete<void>(`/api/cart/${encodeURIComponent(id)}`));
    this.state.update((s) => ({ ...s, lines: s.lines.filter((l) => l.id !== id) }));
  }
}
