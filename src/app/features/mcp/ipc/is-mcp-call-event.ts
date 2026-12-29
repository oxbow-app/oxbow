import { McpCallEvent } from '@mcp/ipc/mcp-call-event';

/** Whether an `mcp-call` event payload has the shape Rust sends. */
export function isMcpCallEvent(value: unknown): value is McpCallEvent {
  if (typeof value !== 'object' || value === null) {
    return false;
  }
  const event = value as Record<string, unknown>;
  if (typeof event['key'] !== 'string') {
    return false;
  }
  if (event['kind'] === 'ended') {
    return true;
  }
  const nullableString = (field: unknown): boolean => field === null || typeof field === 'string';
  return (
    event['kind'] === 'started' &&
    typeof event['tool'] === 'string' &&
    nullableString(event['client']) &&
    nullableString(event['connection'])
  );
}
