import { Signal } from '@angular/core';
import { required, schema, validate } from '@angular/forms/signals';
import { SearchDraft } from '@data-search/models/search-draft';

/** A search: a value to look for, and a scope with at least one table (`scopeSize` counts them). */
export function searchSchema(scopeSize: Signal<number>) {
  return schema<SearchDraft>((path) => {
    required(path.value, { message: 'Enter a value to search for.' });
    validate(path.tables, () =>
      scopeSize() > 0
        ? undefined
        : { kind: 'emptyScope', message: 'No table matches this name in the chosen schema.' },
    );
  });
}
