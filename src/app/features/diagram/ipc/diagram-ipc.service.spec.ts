import { TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { DiagramIpcService } from './diagram-ipc.service';
import { SchemaChange } from './schema-change';
import ddlStatementFixture from '@core/ipc/testing/fixtures/ddl-statement.json';
import schemaChangeFixture from '@core/ipc/testing/fixtures/schema-change.json';
import schemaDiagramFixture from '@core/ipc/testing/fixtures/schema-diagram.json';

describe('DiagramIpcService', () => {
  afterEach(() => clearMocks());

  it('loads the diagram of a schema', async () => {
    const calls: { cmd: string; args: InvokeArgs | undefined }[] = [];
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return schemaDiagramFixture[0];
    });

    const diagram = await TestBed.inject(DiagramIpcService).loadSchemaDiagram('s1', 'public');

    expect(calls).toEqual([
      { cmd: 'load_schema_diagram', args: { sessionId: 's1', schema: 'public' } },
    ]);
    expect(diagram.tables.map((table) => table.name)).toEqual(['open_orders', 'orders']);
  });

  it('previews schema changes by session and schema', async () => {
    const calls: { cmd: string; args: InvokeArgs | undefined }[] = [];
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return ddlStatementFixture;
    });
    const changes = schemaChangeFixture as SchemaChange[];

    const statements = await TestBed.inject(DiagramIpcService).previewSchemaChanges(
      's1',
      'public',
      changes,
    );

    expect(calls).toEqual([
      { cmd: 'preview_schema_changes', args: { sessionId: 's1', schema: 'public', changes } },
    ]);
    expect(statements.map((statement) => statement.change)).toEqual([1]);
  });

  it('applies schema changes by session and schema', async () => {
    const calls: { cmd: string; args: InvokeArgs | undefined }[] = [];
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return null;
    });
    const changes: SchemaChange[] = [{ kind: 'dropTable', table: 'old' }];

    await TestBed.inject(DiagramIpcService).applySchemaChanges('s1', 'public', changes);

    expect(calls).toEqual([
      { cmd: 'apply_schema_changes', args: { sessionId: 's1', schema: 'public', changes } },
    ]);
  });

  it('rejects an apply with how many schema changes stayed applied', async () => {
    mockIPC(() => {
      throw {
        kind: 'schemaChangeFailed',
        index: 1,
        applied: 1,
        error: { kind: 'query', message: "Table 'oxbow.missing' doesn't exist", code: '1146' },
      };
    });

    await expect(
      TestBed.inject(DiagramIpcService).applySchemaChanges('s1', 'oxbow', []),
    ).rejects.toMatchObject({ kind: 'schemaChangeFailed', index: 1, applied: 1 });
  });
});
