import { TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ObjectSelection } from '@core/ipc/common/object-selection';
import { DefinitionsIpcService } from './definitions-ipc.service';

const TRIGGER: ObjectSelection = {
  schema: 'app',
  ref: { kind: 'trigger', name: 'touch', table: 'orders' },
};

describe('DefinitionsIpcService', () => {
  afterEach(() => clearMocks());

  it('previews a definition by schema and object', async () => {
    const calls: { cmd: string; args: InvokeArgs | undefined }[] = [];
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return ['BEGIN', 'COMMIT'];
    });

    const statements = await TestBed.inject(DefinitionsIpcService).previewDefinition(
      's1',
      TRIGGER,
      'CREATE TRIGGER touch …',
    );

    expect(statements).toEqual(['BEGIN', 'COMMIT']);
    expect(calls).toEqual([
      {
        cmd: 'preview_object_definition',
        args: {
          sessionId: 's1',
          schema: 'app',
          object: { kind: 'trigger', name: 'touch', table: 'orders' },
          script: 'CREATE TRIGGER touch …',
        },
      },
    ]);
  });

  it('applies a definition', async () => {
    const calls: string[] = [];
    mockIPC((cmd) => {
      calls.push(cmd);
      return null;
    });

    await TestBed.inject(DefinitionsIpcService).applyDefinition('s1', TRIGGER, 'CREATE …');

    expect(calls).toEqual(['apply_object_definition']);
  });
});
