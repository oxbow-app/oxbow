import { required, schema, validate } from '@angular/forms/signals';
import { McpCreateUserDraft } from '@mcp/models/mcp-create-user-draft';

/** Names both engines take without quoting rules of their own (Rust `mcp::read_only_user::is_valid_name`). */
export const READ_ONLY_USER_NAME = /^[A-Za-z_][A-Za-z0-9_]{0,31}$/;

/** Validation for the read-only login's name, the same rule the backend checks. */
export const mcpCreateUserSchema = schema<McpCreateUserDraft>((path) => {
  required(path.user, { message: 'Enter a name for the new user.' });
  validate(path.user, ({ value }) =>
    value() === '' || READ_ONLY_USER_NAME.test(value())
      ? undefined
      : {
          kind: 'userName',
          message: 'Use up to 32 letters, digits and underscores, starting with a letter.',
        },
  );
});
