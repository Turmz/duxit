import type { Observable } from 'rxjs';
import { map } from 'rxjs/operators';

export type Result<T, E = Error> = { ok: true; value: T } | { ok: false; error: E };

export function mapResult<T, U, E>(r: Result<T, E>, fn: (value: T) => U): Result<U, E> {
  return r.ok ? { ok: true, value: fn(r.value) } : r;
}

export class Repository<TEntity extends { id: K }, K extends string | number = string> {
  private readonly items = new Map<K, TEntity>();

  upsert(entity: TEntity): this {
    this.items.set(entity.id, entity);
    return this;
  }

  find<TKey extends K>(id: TKey): TEntity | undefined {
    return this.items.get(id);
  }
}

export const toNames = <T extends { name: string }>(src$: Observable<T[]>) =>
  src$.pipe(map((list) => list.map((x) => x.name).join(', ')));

export type DeepReadonly<T> = { readonly [P in keyof T]: T[P] extends object ? DeepReadonly<T[P]> : T[P] };
export const assertNever = (x: never): never => {
  throw new Error(`Unexpected: ${String(x satisfies never)}`);
};
