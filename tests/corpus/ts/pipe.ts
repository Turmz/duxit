import { Pipe, PipeTransform } from '@angular/core';

@Pipe({ name: 'listFormat', standalone: true, pure: true })
export class ListFormatPipe implements PipeTransform {
  private readonly cache = new Map<string, Intl.ListFormat>();

  transform(values: readonly string[] | null | undefined, locale = 'da-DK'): string {
    if (!values?.length) return '';
    let fmt = this.cache.get(locale);
    fmt ??= new Intl.ListFormat(locale, { style: 'long', type: 'conjunction' });
    this.cache.set(locale, fmt);
    return fmt.format(values);
  }
}
