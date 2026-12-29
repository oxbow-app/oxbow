import { maxLength, required, schema } from '@angular/forms/signals';
import { NewDatabaseDraft } from '@server-admin/databases/models/database-drafts';

/** The longest database name every server engine keeps (PostgreSQL: 63 bytes). */
const MAX_NAME = 63;

export const newDatabaseSchema = schema<NewDatabaseDraft>((path) => {
  required(path.name, { message: 'Enter a name for the new database.' });
  maxLength(path.name, MAX_NAME, { message: `Use up to ${MAX_NAME} characters.` });
});
