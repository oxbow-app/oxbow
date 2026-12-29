import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { observeConnectionResets } from './connection-reset-observer';
import { invokeCommand } from '@core/ipc/invoke-command';

describe('invokeCommand', () => {
  afterEach(() => clearMocks());

  it('tells the reset observers which session the failed command ran on', async () => {
    mockIPC(() => {
      throw {
        kind: 'connectionReset',
        statementMayHaveRun: false,
        transactionLost: true,
        reconnected: true,
        message: 'lost',
      };
    });
    const seen: (string | null)[] = [];
    const stop = observeConnectionResets((_error, sessionId) => seen.push(sessionId));

    await expect(invokeCommand('run_query', { sessionId: 's1' })).rejects.toMatchObject({
      kind: 'connectionReset',
    });
    await expect(invokeCommand('list_connections')).rejects.toMatchObject({
      kind: 'connectionReset',
    });
    stop();

    expect(seen).toEqual(['s1', null]);
  });
});
