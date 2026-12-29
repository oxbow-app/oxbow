import { TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { HistoryIpcService } from './history-ipc.service';
import { HistoryEntry } from './history-entry';

const entry: HistoryEntry = {
  sql: 'select 1',
  connectionId: 'c1',
  executedAtMs: 1,
  durationMs: 2,
  rows: 1,
  error: null,
};

describe('HistoryIpcService', () => {
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let ipc: HistoryIpcService;

  beforeEach(() => {
    calls = [];
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return cmd === 'list_history' ? [entry] : null;
    });
    ipc = TestBed.inject(HistoryIpcService);
  });

  afterEach(() => clearMocks());

  it('lists with the connection, the search and the limit', async () => {
    await expect(ipc.list({ connectionId: 'c1', search: 'sel', limit: 50 })).resolves.toEqual([
      entry,
    ]);

    expect(calls[0]).toEqual({
      cmd: 'list_history',
      args: { connectionId: 'c1', search: 'sel', limit: 50 },
    });
  });

  it('sends nulls for the options it was not given', async () => {
    await ipc.list({ limit: 10 });

    expect(calls[0].args).toEqual({ connectionId: null, search: null, limit: 10 });
  });

  it('deletes one entry', async () => {
    const entry = {
      sql: 'select 1',
      connectionId: 'a',
      executedAtMs: 1,
      durationMs: 2,
      rows: 1,
      error: null,
    };
    await ipc.delete(entry);

    expect(calls[0].cmd).toBe('delete_history_entry');
    expect(calls[0].args).toEqual({ entry });
  });

  it('clears the history', async () => {
    await ipc.clear();

    expect(calls[0].cmd).toBe('clear_history');
  });

  it('rejects with an IpcError', async () => {
    mockIPC(() => {
      throw { kind: 'historyIo' };
    });

    await expect(ipc.clear()).rejects.toEqual({ kind: 'historyIo' });
  });
});
