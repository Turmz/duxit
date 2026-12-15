export interface Product {
  id: string;
  name: string;
  price: number;
  discount: number;
  tags?: string[];
}

export enum OrderStatus {
  Pending = 'pending',
  Paid = 'paid',
  Shipped = 'shipped',
}

export const enum Currency {
  EUR = 'EUR',
  DKK = 'DKK',
}

export declare namespace Api {
  interface Page<T> {
    items: T[];
    next?: string;
  }
}

export abstract class Entity {
  protected constructor(public readonly id: string) {}
  abstract describe(): string;
}
