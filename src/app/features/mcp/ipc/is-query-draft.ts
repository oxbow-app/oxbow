import { QueryDraft } from '@mcp/ipc/query-draft';

const COUNTS = ['reads', 'writes', 'schemaChanges', 'other'];

/** Whether an `mcp-query-draft` payload has the shape of a `QueryDraft`. */
export function isQueryDraft(payload: unknown): payload is QueryDraft {
  if (typeof payload !== 'object' || payload === null) {
    return false;
  }
  const draft = payload as Record<string, unknown>;
  const summary = draft['summary'] as Record<string, unknown> | null | undefined;
  return (
    typeof draft['id'] === 'string' &&
    typeof draft['connectionId'] === 'string' &&
    typeof draft['connectionName'] === 'string' &&
    typeof draft['sql'] === 'string' &&
    typeof summary === 'object' &&
    summary !== null &&
    COUNTS.every((count) => typeof summary[count] === 'number')
  );
}
