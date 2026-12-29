import { McpCallStarted } from '@mcp/ipc/mcp-call-event';
import { describeCall } from '@mcp/live-calls/describe-call';

describe('describeCall', () => {
  const call: McpCallStarted = {
    kind: 'started',
    key: '1:7',
    client: 'claude-code',
    tool: 'run_query',
    connection: 'Bookshop',
  };

  it('says who is doing what where, and offers Cancel for a statement', () => {
    expect(describeCall(call)).toEqual({
      text: 'Claude Code is running a query on Bookshop',
      cancellable: true,
    });
  });

  it('offers no Cancel for a call that runs no statement', () => {
    expect(describeCall({ ...call, tool: 'propose_changes' })).toEqual({
      text: 'Claude Code is proposing changes on Bookshop',
      cancellable: false,
    });
  });

  it('leaves out the connection when the call names none', () => {
    expect(describeCall({ ...call, tool: 'list_connections', connection: null }).text).toBe(
      'Claude Code is listing the connections',
    );
  });
});
