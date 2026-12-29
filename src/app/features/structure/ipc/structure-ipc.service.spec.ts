import { TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { StructureIpcService } from './structure-ipc.service';
import tableStructureFixture from '@core/ipc/testing/fixtures/table-structure.json';

describe('StructureIpcService', () => {
  afterEach(() => clearMocks());

  it('loads a table structure by session, schema and table', async () => {
    const calls: { cmd: string; args: InvokeArgs | undefined }[] = [];
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return tableStructureFixture[0];
    });

    const structure = await TestBed.inject(StructureIpcService).loadTableStructure(
      's1',
      'public',
      'orders',
    );

    expect(calls).toEqual([
      { cmd: 'load_table_structure', args: { sessionId: 's1', schema: 'public', table: 'orders' } },
    ]);
    expect(structure.name).toBe('orders');
  });

  it('rejects with the typed error the command fails with', async () => {
    mockIPC(() => {
      throw { kind: 'query', message: 'public.nope does not exist', code: '42P01' };
    });

    await expect(
      TestBed.inject(StructureIpcService).loadTableStructure('s1', 'public', 'nope'),
    ).rejects.toMatchObject({ kind: 'query', code: '42P01' });
  });
});
