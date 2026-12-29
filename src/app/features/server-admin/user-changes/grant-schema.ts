import { required, schema, validate } from '@angular/forms/signals';
import { GrantDraft } from '@server-admin/user-changes/models/user-change-drafts';

/** The scopes that name a database, a schema, a table or an owner. */
const NEEDS_DATABASE = new Set(['database']);
const NEEDS_SCHEMA = new Set(['schema', 'table', 'allTables']);

/** A grant: the objects its scope names, and at least one privilege. */
export const grantSchema = schema<GrantDraft>((path) => {
  required(path.database, {
    when: ({ valueOf }) => NEEDS_DATABASE.has(valueOf(path.scope)),
    message: 'Choose a database.',
  });
  required(path.schema, {
    when: ({ valueOf }) => NEEDS_SCHEMA.has(valueOf(path.scope)),
    message: 'Choose a schema.',
  });
  required(path.table, {
    when: ({ valueOf }) => valueOf(path.scope) === 'table',
    message: 'Choose a table.',
  });
  required(path.owner, {
    when: ({ valueOf }) => valueOf(path.scope) === 'defaultTables',
    message: 'Enter the role whose new tables get these privileges.',
  });
  validate(path.privileges, ({ value }) =>
    value().length > 0
      ? undefined
      : { kind: 'noPrivileges', message: 'Choose at least one privilege.' },
  );
});
