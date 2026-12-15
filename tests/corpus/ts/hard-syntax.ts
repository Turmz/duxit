import { Component, signal, type Signal } from '@angular/core';
import type * as Models from './models';
export type * from './models';

export function first<const T extends readonly unknown[]>(items: T): T[0] {
  return items[0];
}

export class Counter {
  accessor count = 0;
  static #instances = 0;
  declare readonly brand: unique symbol;
  constructor(private readonly label: string, public step = 1) {
    Counter.#instances++;
  }
}

const config = { retries: 3, mode: 'fast' } as const satisfies Record<string, unknown>;

@Component({
  selector: 'app-hard',
  template: `<p [title]="label">{{ value() }}</p>
  @let doubled = value() * 2;
  <span>{{ doubled }}</span>`,
})
export class HardComponent {
  readonly value: Signal<number> = signal(config.retries);
  label = `Total: ${config.retries}`;
  model?: Models.Product;
  handle = async <T,>(x: T): Promise<T> => x;
}
