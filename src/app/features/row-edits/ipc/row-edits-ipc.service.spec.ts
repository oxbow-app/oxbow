import { TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { PendingChange } from './pending-change';
import { RowEditsIpcService } from './row-edits-ipc.service';

describe('RowEditsIpcService', () => {
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let ipc: RowEditsIpcService;

  beforeEach(() => {
    calls = [];
    ipc = TestBed.inject(RowEditsIpcService);
  });

  afterEach(() => clearMocks());

  function respond(handler: (cmd: string, args: InvokeArgs | undefined) => unknown): void {
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return handler(cmd, args);
    });
  }

  it('applies edits to a table', async () => {
    const changes: PendingChange[] = [{ kind: 'delete', key: [['id', { type: 'int', value: 1 }]] }];
    respond(() => ({ rowsAffected: 1 }));

    await expect(
      ipc.applyEdits('session-1', { schema: 'public', table: 'items' }, changes),
    ).resolves.toEqual({ rowsAffected: 1 });
    expect(calls[0]).toEqual({
      cmd: 'apply_edits',
      args: { sessionId: 'session-1', table: { schema: 'public', table: 'items' }, changes },
    });
  });

  it('previews edits through preview_edits', async () => {
    const preview = { sql: 'DELETE FROM "items" WHERE "id" = $1', params: [], rendered: '' };
    respond(() => [preview]);

    await expect(
      ipc.previewEdits('session-1', { schema: null, table: 'items' }, []),
    ).resolves.toEqual([preview]);
    expect(calls[0]).toEqual({
      cmd: 'preview_edits',
      args: { sessionId: 'session-1', table: { schema: null, table: 'items' }, changes: [] },
    });
  });

  it('rejects edits with the failing change', async () => {
    respond(() => Promise.reject({ kind: 'rowCountMismatch', index: 0, rowsAffected: 0 }));

    await expect(ipc.applyEdits('session-1', { schema: null, table: 'items' }, [])).rejects.toEqual(
      { kind: 'rowCountMismatch', index: 0, rowsAffected: 0 },
    );
  });
});
