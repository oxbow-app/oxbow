import { McpActivityEntry } from '@mcp/ipc/mcp-activity-entry';
import { toMcpActivityItem } from '@mcp/activity/to-mcp-activity-item';

describe('toMcpActivityItem', () => {
  const entry: McpActivityEntry = {
    at: '2026-10-23T18:00:00Z',
    client: 'claude-code',
    tool: 'run_query',
    connectionId: 'c2',
    connectionName: 'Inventory',
    sql: 'SELECT 1',
    result: 'done',
    rows: 3,
    millis: 12,
    message: null,
  };
  const engines = new Map([['c2', 'mySql' as const]]);
  const now = new Date('2026-10-23T18:05:00Z');

  it('says how many rows came back and how long it took', () => {
    expect(toMcpActivityItem(entry, 0, engines, now).outcome).toBe('3 rows in 12 ms');
    expect(toMcpActivityItem({ ...entry, rows: 1 }, 0, engines, now).outcome).toBe(
      '1 row in 12 ms',
    );
  });

  it('says how many rows a row change affected', () => {
    const write = { ...entry, tool: 'execute_statement', sql: 'DELETE FROM t', rows: 2 };
    expect(toMcpActivityItem(write, 0, engines, now).outcome).toBe('2 rows changed in 12 ms');
  });

  it('shows why a call was blocked', () => {
    const blocked = { ...entry, result: 'blocked' as const, rows: null, message: 'Blocked: no.' };
    expect(toMcpActivityItem(blocked, 0, engines, now).outcome).toBe('Blocked: no.');
  });

  it('highlights the SQL with the connection’s engine', () => {
    expect(toMcpActivityItem(entry, 0, engines, now).engine).toBe('mySql');
    expect(toMcpActivityItem({ ...entry, connectionId: null }, 0, engines, now).engine).toBe(
      'postgres',
    );
  });

  it('says what the tool did in plain words, keeping its name for the tooltip', () => {
    const item = toMcpActivityItem(entry, 0, engines, now);
    expect(item.action).toBe('Ran a query');
    expect(item.tool).toBe('run_query');
    expect(toMcpActivityItem({ ...entry, tool: 'new_tool' }, 0, engines, now).action).toBe(
      'new_tool',
    );
  });
});
