import { ConnectionUrlFields } from '@connections/draft/parse-connection-url';
import { fileName } from '@shared/files/file-name';

/** A name for a connection filled in from a URL: its file's name, its database, or else its host. */
export function urlConnectionName(fields: ConnectionUrlFields): string {
  if (fields.engine === 'sqlite') {
    return fileName(fields.database);
  }
  return fields.database || fields.host;
}
