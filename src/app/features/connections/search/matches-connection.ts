import { ConnectionConfig } from '@connections/ipc/connection-config';
import { foldText } from '@connections/search/fold-text';
import { ENGINE_LABELS } from '@shared/engines/engine-labels';

/**
 * Whether `connection` matches the search `terms` (already folded with `foldText`): each term must appear in its
 * name, host, database (the file's path for a file database) or engine.
 */
export function matchesConnection(connection: ConnectionConfig, terms: readonly string[]): boolean {
  const haystack = foldText(
    [
      connection.name,
      connection.host,
      connection.database ?? '',
      connection.engine,
      ENGINE_LABELS[connection.engine],
    ].join('\n'),
  );
  return terms.every((term) => haystack.includes(term));
}
