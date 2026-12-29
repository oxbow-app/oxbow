import { schema, validate } from '@angular/forms/signals';
import { IndexDraft } from '@diagram/models/index-draft';

/** Validation for Add Index: at least one column. */
export const indexSchema = schema<IndexDraft>((path) => {
  validate(path.columns, ({ value }) =>
    value().length > 0 ? undefined : { kind: 'noColumns', message: 'Choose at least one column.' },
  );
});
