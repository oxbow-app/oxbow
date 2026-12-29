import { required, schema } from '@angular/forms/signals';
import { McpUserDraft } from '@mcp/models/mcp-user-draft';

/** Validation for the MCP user form: a user name is required; the password may be empty. */
export const mcpUserSchema = schema<McpUserDraft>((path) => {
  required(path.user, { message: 'Enter the database user agents log in as.' });
});
