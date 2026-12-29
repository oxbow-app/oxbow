import { required, schema, validateTree } from '@angular/forms/signals';
import { PasswordDraft } from '@server-admin/user-changes/models/user-change-drafts';

/** A password and its confirmation, which must match; the error goes on the confirmation. */
export const passwordSchema = schema<PasswordDraft>((path) => {
  required(path.password, { message: 'Enter a password.' });
  validateTree(path, ({ valueOf, fieldTreeOf }) =>
    valueOf(path.confirmation) === valueOf(path.password)
      ? undefined
      : {
          kind: 'passwordMismatch',
          message: 'The passwords don’t match.',
          fieldTree: fieldTreeOf(path.confirmation),
        },
  );
});
