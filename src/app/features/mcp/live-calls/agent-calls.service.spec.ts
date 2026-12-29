import { TestBed } from '@angular/core/testing';
import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { AgentCallsService, SHOW_CALLS_AFTER_MS } from '@mcp/live-calls/agent-calls.service';

describe('AgentCallsService', () => {
  const started = {
    kind: 'started',
    key: '1:7',
    client: 'claude-code',
    tool: 'run_query',
    connection: 'Bookshop',
  };
  let calls: { cmd: string; args: unknown }[];
  let service: AgentCallsService;

  beforeEach(async () => {
    calls = [];
    mockIPC(
      (cmd, args) => {
        calls.push({ cmd, args });
        return undefined;
      },
      { shouldMockEvents: true },
    );
    service = TestBed.inject(AgentCallsService);
    // Lets the service start listening.
    await new Promise((resolve) => setTimeout(resolve));
  });

  afterEach(async () => {
    TestBed.resetTestingModule();
    await new Promise((resolve) => setTimeout(resolve));
    clearMocks();
  });

  it('shows a call that runs long enough and drops it when it ends', async () => {
    await emit('mcp-call', started);
    expect(service.calls()).toEqual([]);

    await new Promise((resolve) => setTimeout(resolve, SHOW_CALLS_AFTER_MS + 50));
    expect(service.calls().map((call) => call.key)).toEqual(['1:7']);

    await emit('mcp-call', { kind: 'ended', key: '1:7' });
    expect(service.calls()).toEqual([]);
  });

  it('never shows a call that ends quickly', async () => {
    await emit('mcp-call', started);
    await emit('mcp-call', { kind: 'ended', key: '1:7' });

    await new Promise((resolve) => setTimeout(resolve, SHOW_CALLS_AFTER_MS + 50));
    expect(service.calls()).toEqual([]);
  });

  it('cancels a call by its key', async () => {
    await service.cancel('1:7');
    expect(calls).toContainEqual({ cmd: 'cancel_mcp_call', args: { key: '1:7' } });
  });
});
