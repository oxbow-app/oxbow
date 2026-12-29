import { required, schema } from '@angular/forms/signals';
import { LinkDraft } from '@diagram/models/link-draft';

/** Validation for the New Foreign Key sheet: the key needs a name. */
export const linkSchema = schema<LinkDraft>((path) => {
  required(path.name, { message: 'Name the foreign key.' });
});
