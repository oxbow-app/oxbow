import { Signal } from '@angular/core';
import { apply, required, schema, validate } from '@angular/forms/signals';
import { READ_ONLY_USER_NAME } from '@mcp/users/mcp-create-user-schema';
import { NewUserDraft } from '@server-admin/user-changes/models/user-change-drafts';
import { passwordSchema } from '@server-admin/user-changes/password-schema';

/**
 * A new user: a name both engines take without quoting rules (the rule the agents' read-only user follows), a
 * host where users have one, and a confirmed password.
 */
export function newUserSchema(userHosts: Signal<boolean>) {
  return schema<NewUserDraft>((path) => {
    required(path.name, { message: 'Enter a name for the new user.' });
    validate(path.name, ({ value }) =>
      value() === '' || READ_ONLY_USER_NAME.test(value())
        ? undefined
        : {
            kind: 'userName',
            message: 'Use up to 32 letters, digits and underscores, starting with a letter.',
          },
    );
    required(path.host, {
      when: () => userHosts(),
      message: 'Enter the host the user connects from, or % for any host.',
    });
    apply(path.credentials, passwordSchema);
  });
}
