import { McpHiddenObjects } from '@mcp/ipc/mcp-status';

/** "Hides 2 tables and 1 column from agents.", or null when nothing is hidden. */
export function toHiddenSummary(hidden: McpHiddenObjects): string | null {
  const parts = [
    count(hidden.tables.length, 'table', 'tables'),
    count(hidden.columns.length, 'column', 'columns'),
  ].filter((part) => part !== null);
  if (parts.length === 0) {
    return null;
  }
  return `Hides ${parts.join(' and ')} from agents.`;
}

function count(amount: number, one: string, many: string): string | null {
  if (amount === 0) {
    return null;
  }
  return `${amount} ${amount === 1 ? one : many}`;
}
