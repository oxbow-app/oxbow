import { ApplicationRef } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ConnectionsStoreService } from '@connections/connections-store.service';
import { ConnectionLayoutService } from '@connections/groups/connection-layout.service';
import { ConnectionConfig } from '@connections/ipc/connection-config';
import { ConnectionLayout } from '@connections/ipc/connection-layout';

const connection = (id: string): ConnectionConfig => ({
  id,
  name: id,
  engine: 'postgres',
  host: 'localhost',
  port: 5432,
  user: 'u',
  database: null,
  tls: 'prefer',
  caFile: null,
  clientCertificate: null,
  secretRef: null,
  ssh: null,
  queryTimeoutSeconds: null,
  readOnly: false,
});

describe('ConnectionLayoutService', () => {
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let saved: ConnectionLayout | null;
  let failSave: boolean;

  beforeEach(() => {
    calls = [];
    // A file from before the free order: groups, no order.
    saved = {
      order: [],
      groups: [{ id: 'g', name: 'Work', collapsed: false, connectionIds: ['b'] }],
    };
    failSave = false;
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      switch (cmd) {
        case 'list_connections':
          return ['a', 'b', 'c'].map(connection);
        case 'connection_layout':
          return saved;
        case 'save_connection_layout':
          if (failSave) {
            return Promise.reject({ kind: 'connectionStore', message: 'disk full' });
          }
          saved = (args as { layout: ConnectionLayout }).layout;
          return null;
        default:
          return null;
      }
    });
  });

  afterEach(() => clearMocks());

  async function loaded(): Promise<ConnectionLayoutService> {
    const layout = TestBed.inject(ConnectionLayoutService);
    TestBed.inject(ConnectionsStoreService);
    await settle();
    return layout;
  }

  const settle = async () => {
    for (let round = 0; round < 3; round++) {
      await TestBed.inject(ApplicationRef).whenStable();
      await new Promise((resolve) => setTimeout(resolve));
    }
  };

  const lastSave = () =>
    calls.filter((call) => call.cmd === 'save_connection_layout').at(-1)?.args as
      { layout: ConnectionLayout } | undefined;

  it('has no groups when the backend has no layout', async () => {
    saved = null;

    expect((await loaded()).groups()).toEqual([]);
  });

  it('saves an older file whole on the first change, groups after the ungrouped connections', async () => {
    const layout = await loaded();

    await layout.setCollapsed('g', true);

    expect(lastSave()?.layout).toEqual({
      order: [
        { kind: 'connection', id: 'a' },
        { kind: 'connection', id: 'c' },
        { kind: 'group', id: 'g' },
      ],
      groups: [{ id: 'g', name: 'Work', collapsed: true, connectionIds: ['b'] }],
    });
  });

  it('creates a group from a connection in its place, holding it', async () => {
    const layout = await loaded();

    const created = await layout.create('Home', 'c');

    expect(created?.name).toBe('Home');
    expect(lastSave()?.layout.order).toEqual([
      { kind: 'connection', id: 'a' },
      { kind: 'group', id: created?.id },
      { kind: 'group', id: 'g' },
    ]);
    expect(lastSave()?.layout.groups.map((group) => [group.name, group.connectionIds])).toEqual([
      ['Work', ['b']],
      ['Home', ['c']],
    ]);
    expect(layout.layout()).toEqual(lastSave()?.layout);
  });

  it('takes a connection out of its group to a place at the top level', async () => {
    const layout = await loaded();

    await layout.move({ kind: 'item', placement: { id: 'b', groupId: null, index: 0 } });

    expect(lastSave()?.layout).toEqual({
      order: [
        { kind: 'connection', id: 'b' },
        { kind: 'connection', id: 'a' },
        { kind: 'connection', id: 'c' },
        { kind: 'group', id: 'g' },
      ],
      groups: [{ id: 'g', name: 'Work', collapsed: false, connectionIds: [] }],
    });
    expect(calls.some((call) => call.cmd === 'reorder_connections')).toBe(false);
  });

  it('moves a group between connections', async () => {
    const layout = await loaded();

    await layout.move({ kind: 'group', placement: { id: 'g', to: 1 } });

    expect(lastSave()?.layout.order.map((entry) => entry.id)).toEqual(['a', 'g', 'c']);
  });

  it('renames and deletes a group, keeping its connections where it was', async () => {
    const layout = await loaded();

    await layout.rename('g', 'Clients');
    expect(layout.groups()[0].name).toBe('Clients');

    await layout.remove('g');
    expect(lastSave()?.layout).toEqual({
      order: [
        { kind: 'connection', id: 'a' },
        { kind: 'connection', id: 'c' },
        { kind: 'connection', id: 'b' },
      ],
      groups: [],
    });
    expect(calls.some((call) => call.cmd === 'delete_connection')).toBe(false);
  });

  it('puts the saved layout back when saving fails', async () => {
    const layout = await loaded();
    failSave = true;

    await expect(layout.rename('g', 'Lost')).rejects.toBeDefined();
    await settle();

    expect(layout.groups()[0].name).toBe('Work');
  });

  it('changes nothing until the layout and the connections have loaded', async () => {
    const layout = TestBed.inject(ConnectionLayoutService);

    await layout.create('Early', null);

    expect(lastSave()).toBeUndefined();
  });
});
