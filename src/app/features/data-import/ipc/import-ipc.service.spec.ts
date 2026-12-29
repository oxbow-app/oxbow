import { TestBed } from '@angular/core/testing';
import { Channel, InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ImportEvent } from './import-event';
import { ImportIpcService } from './import-ipc.service';
import { ImportOptions } from './import-options';
import { ImportTarget } from './import-target';

const options: ImportOptions = {
  format: null,
  separator: null,
  encoding: null,
  headerRow: true,
  sheet: null,
  emptyAsNull: true,
};

const target: ImportTarget = {
  kind: 'existingTable',
  schema: 'public',
  table: 'people',
  columns: [{ source: 'Name', target: 'name' }],
};

describe('ImportIpcService', () => {
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let ipc: ImportIpcService;

  beforeEach(() => {
    calls = [];
    ipc = TestBed.inject(ImportIpcService);
  });

  afterEach(() => clearMocks());

  function respond(handler: (cmd: string, args: InvokeArgs | undefined) => unknown): void {
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return handler(cmd, args);
    });
  }

  it('asks for a preview with the session, the path and the options', async () => {
    respond(() => ({ format: 'csv', columns: [] }));

    await ipc.preview('s1', '/tmp/people.csv', options);

    expect(calls).toEqual([
      { cmd: 'preview_import', args: { sessionId: 's1', path: '/tmp/people.csv', options } },
    ]);
  });

  it('imports a file, reporting the rows inserted so far', async () => {
    respond((_cmd, args) => {
      const channel = (args as { onEvent: Channel<ImportEvent> }).onEvent;
      channel.onmessage({ kind: 'progress', rowsImported: 500 });
      channel.onmessage({ kind: 'progress', rowsImported: 700 });
      return { rowsImported: 700, createdTable: false };
    });
    const progress: number[] = [];

    const summary = await ipc.importFile('s1', '/tmp/people.csv', options, target, (rows) =>
      progress.push(rows),
    );

    expect(summary).toEqual({ rowsImported: 700, createdTable: false });
    expect(progress).toEqual([500, 700]);
    expect(calls[0].cmd).toBe('import_file');
    expect(calls[0].args).toMatchObject({
      sessionId: 's1',
      path: '/tmp/people.csv',
      options,
      target,
    });
  });

  it('rejects a failing row with the typed error', async () => {
    const failure = {
      kind: 'importRowFailed',
      row: 3,
      error: { kind: 'query', message: 'duplicate key', code: '23505' },
    };
    respond(() => {
      throw failure;
    });

    await expect(ipc.importFile('s1', '/tmp/p.csv', options, target)).rejects.toEqual(failure);
  });

  it('stops the import of a session', async () => {
    respond(() => undefined);

    await ipc.stop('s1');

    expect(calls).toEqual([{ cmd: 'stop_import', args: { sessionId: 's1' } }]);
  });
});
