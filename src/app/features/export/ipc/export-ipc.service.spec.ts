import { TestBed } from '@angular/core/testing';
import { Channel, InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ExportIpcService } from './export-ipc.service';
import { ExportEvent } from './export-event';
import { ExportOptions } from './export-options';
import { ExportSource } from './export-source';

const options: ExportOptions = {
  delimiter: 'semicolon',
  includeHeader: true,
  nullAsText: false,
  decimalsAsNumbers: false,
  byteOrderMark: false,
  table: { schema: null, table: 'items' },
};

const page: ExportSource = {
  kind: 'result',
  resultId: 'result-1',
  scope: { kind: 'page', offset: 0, size: 100 },
  columns: null,
};

describe('ExportIpcService', () => {
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let ipc: ExportIpcService;

  beforeEach(() => {
    calls = [];
    ipc = TestBed.inject(ExportIpcService);
  });

  afterEach(() => clearMocks());

  function respond(handler: (cmd: string, args: InvokeArgs | undefined) => unknown): void {
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return handler(cmd, args);
    });
  }

  it('asks for the export as text with the source, format and options', async () => {
    respond(() => 'id;name\r\n1;a\r\n');

    await expect(ipc.exportToString(page, 'csv', options)).resolves.toBe('id;name\r\n1;a\r\n');
    expect(calls).toEqual([
      { cmd: 'export_to_string', args: { source: page, format: 'csv', options } },
    ]);
  });

  it('rejects a copy of a re-run with the typed error', async () => {
    respond(() => {
      throw { kind: 'needsLoadedRows' };
    });

    await expect(
      ipc.exportToString({ kind: 'query', sessionId: 's1', sql: 'select 1' }, 'json', options),
    ).rejects.toEqual({ kind: 'needsLoadedRows' });
  });

  it('writes a file, reporting the progress events of a re-run', async () => {
    respond((_cmd, args) => {
      const channel = (args as { onEvent: Channel<ExportEvent> }).onEvent;
      channel.onmessage({ kind: 'progress', rowsWritten: 1000 });
      channel.onmessage({ kind: 'progress', rowsWritten: 2500 });
      return { rowsWritten: 2600 };
    });
    const progress: number[] = [];
    const source: ExportSource = {
      kind: 'table',
      sessionId: 's1',
      schema: 'public',
      table: 'items',
      view: { sort: [], filter: null },
    };

    const result = await ipc.exportToFile(source, 'xlsx', options, '/tmp/items.xlsx', (rows) =>
      progress.push(rows),
    );

    expect(result).toEqual({ rowsWritten: 2600 });
    expect(progress).toEqual([1000, 2500]);
    expect(calls[0].cmd).toBe('export_to_file');
    expect(calls[0].args).toMatchObject({
      source,
      format: 'xlsx',
      options,
      path: '/tmp/items.xlsx',
    });
  });

  it('rejects a cancelled re-run with cancelled', async () => {
    respond(() => {
      throw { kind: 'cancelled' };
    });

    await expect(ipc.exportToFile(page, 'csv', options, '/tmp/x.csv')).rejects.toEqual({
      kind: 'cancelled',
    });
  });
});
