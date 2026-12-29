import { required, schema } from '@angular/forms/signals';
import { ForeignKeyDraft } from '@diagram/models/foreign-key-draft';

/** Validation for Add Foreign Key: the column, the table and the column it references. */
export const foreignKeySchema = schema<ForeignKeyDraft>((path) => {
  required(path.column, { message: 'Choose the column that holds the reference.' });
  required(path.referencedTable, { message: 'Choose the table it references.' });
  required(path.referencedColumn, { message: 'Choose the column it references.' });
});
