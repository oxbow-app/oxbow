import { TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { Utf16Span } from './utf16-span';
import { SqlIpcService } from './sql-ipc.service';

describe('SqlIpcService', () => {
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let ipc: SqlIpcService;

  beforeEach(() => {
    calls = [];
    ipc = TestBed.inject(SqlIpcService);
  });

  afterEach(() => clearMocks());

  it('splits a script into UTF-16 spans that slice the original string', async () => {
    const script = "SELECT '🦀'; SELECT 2";
    const spans: Utf16Span[] = [
      { start: 0, end: 11 },
      { start: 13, end: 21 },
    ];
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return spans;
    });

    const result = await ipc.splitStatements('postgres', script);

    expect(calls).toEqual([{ cmd: 'split_statements', args: { engine: 'postgres', script } }]);
    expect(result.map((span) => script.slice(span.start, span.end))).toEqual([
      "SELECT '🦀'",
      'SELECT 2',
    ]);
  });

  it('asks for the statement at a cursor', async () => {
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return { start: 0, end: 8 };
    });

    await expect(ipc.statementAt('mySql', 'SELECT 1', 3)).resolves.toEqual({ start: 0, end: 8 });
    expect(calls).toEqual([
      { cmd: 'statement_at', args: { engine: 'mySql', script: 'SELECT 1', cursor: 3 } },
    ]);
  });

  it('resolves with null when the script has no statements', async () => {
    mockIPC(() => null);

    await expect(ipc.statementAt('postgres', '  ', 0)).resolves.toBeNull();
  });
});
