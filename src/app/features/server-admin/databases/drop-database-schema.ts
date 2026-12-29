import { required, schema, validateTree } from '@angular/forms/signals';
import { DropDatabaseDraft } from '@server-admin/databases/models/database-drafts';

/** A database to drop, and its name typed again exactly; the error goes on the typed name. */
export const dropDatabaseSchema = schema<DropDatabaseDraft>((path) => {
  required(path.name, { message: 'Choose the database to drop.' });
  validateTree(path, ({ valueOf, fieldTreeOf }) =>
    valueOf(path.confirmation) === valueOf(path.name)
      ? undefined
      : {
          kind: 'nameMismatch',
          message: 'Type the database’s name exactly to drop it.',
          fieldTree: fieldTreeOf(path.confirmation),
        },
  );
});
