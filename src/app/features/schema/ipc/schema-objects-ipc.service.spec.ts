import { TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { SchemaObjectsIpcService } from './schema-objects-ipc.service';
import schemaObjectsFixture from '@core/ipc/testing/fixtures/schema-objects.json';

describe('SchemaObjectsIpcService', () => {
  afterEach(() => clearMocks());

  it('loads the objects of a schema', async () => {
    const calls: { cmd: string; args: InvokeArgs | undefined }[] = [];
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return schemaObjectsFixture[0];
    });

    const objects = await TestBed.inject(SchemaObjectsIpcService).loadSchemaObjects('s1', 'public');

    expect(calls).toEqual([
      { cmd: 'load_schema_objects', args: { sessionId: 's1', schema: 'public' } },
    ]);
    expect(objects.routines.map((routine) => routine.name)).toEqual(['add', 'purge']);
  });

  it('loads one object definition, passing a routine signature along', async () => {
    const calls: { cmd: string; args: InvokeArgs | undefined }[] = [];
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return 'CREATE FUNCTION add() ...';
    });
    const object = { kind: 'function', name: 'add', signature: 'integer, text' } as const;

    const ddl = await TestBed.inject(SchemaObjectsIpcService).loadObjectDefinition(
      's1',
      'public',
      object,
    );

    expect(ddl).toBe('CREATE FUNCTION add() ...');
    expect(calls).toEqual([
      { cmd: 'load_object_definition', args: { sessionId: 's1', schema: 'public', object } },
    ]);
  });
});
