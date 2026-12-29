import { McpActivityEntry } from '@mcp/ipc/mcp-activity-entry';

const RESULTS: readonly unknown[] = ['done', 'blocked', 'error', 'review'];

/** Whether an `mcp-activity` payload has the shape of an `McpActivityEntry`. */
export function isMcpActivityEntry(payload: unknown): payload is McpActivityEntry {
  if (typeof payload !== 'object' || payload === null) {
    return false;
  }
  const entry = payload as Record<string, unknown>;
  return (
    typeof entry['at'] === 'string' &&
    typeof entry['tool'] === 'string' &&
    typeof entry['millis'] === 'number' &&
    RESULTS.includes(entry['result'])
  );
}
