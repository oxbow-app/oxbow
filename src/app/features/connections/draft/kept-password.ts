import { ConnectionUrlFields } from '@connections/draft/parse-connection-url';
import { ConnectionDraft } from '@connections/models/connection-draft';

/**
 * The password to keep when a URL brings none. URLs here usually come from the URL field, which never shows the
 * password, so editing one must not lose it; a URL for another server or user must not inherit it.
 */
export function keptPassword(draft: ConnectionDraft, fields: ConnectionUrlFields): string {
  const sameTarget =
    draft.engine === fields.engine && draft.host === fields.host && draft.user === fields.user;
  return sameTarget ? draft.password : '';
}
