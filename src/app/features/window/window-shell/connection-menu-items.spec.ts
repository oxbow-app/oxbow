import { ConnectionConfig } from '@connections/ipc/connection-config';
import { connectionMenuItems } from './connection-menu-items';

const connection = (id: string, name: string): ConnectionConfig => ({
  id,
  name,
  engine: 'postgres',
  host: 'localhost',
  port: 5432,
  user: 'u',
  database: 'd',
  tls: 'prefer',
  caFile: null,
  clientCertificate: null,
  secretRef: null,
  ssh: null,
  queryTimeoutSeconds: null,
  readOnly: false,
});

describe('connectionMenuItems', () => {
  const a = connection('a', 'Alpha');
  const b = connection('b', 'Beta');
  const none = { order: [], groups: [] };
  const actions = {
    switchTo: vi.fn(),
    backUp: vi.fn(),
    restore: vi.fn(),
    searchData: vi.fn(),
    manage: vi.fn(),
    disconnect: vi.fn(),
  };

  beforeEach(() => vi.clearAllMocks());

  it('lists the connections, marks the current one, then Back Up, Restore, Search Data, Manage and Disconnect', () => {
    const items = connectionMenuItems([a, b], none, 'a', actions);

    expect(items.map((item) => (item.kind === 'item' ? item.text : item.kind))).toEqual([
      '✓ Alpha',
      'Beta',
      'separator',
      'Back Up…',
      'Restore…',
      'separator',
      'Search Data…',
      'separator',
      'Manage Connections…',
      'Disconnect',
    ]);
  });

  it('switches only to the other connections', () => {
    const [current, other, , backUp, restore, , searchData, , manage, disconnect] =
      connectionMenuItems([a, b], none, 'a', actions);
    const choose = (item: typeof current) => {
      if (item.kind === 'item') item.choose();
    };

    choose(current);
    expect(actions.switchTo).not.toHaveBeenCalled();
    choose(other);
    expect(actions.switchTo).toHaveBeenCalledWith(b);
    choose(backUp);
    choose(restore);
    choose(searchData);
    choose(manage);
    choose(disconnect);
    expect(actions.backUp).toHaveBeenCalled();
    expect(actions.restore).toHaveBeenCalled();
    expect(actions.searchData).toHaveBeenCalled();
    expect(actions.manage).toHaveBeenCalled();
    expect(actions.disconnect).toHaveBeenCalled();
  });

  it('shows each group with connections as a submenu, in the list’s order', () => {
    const c = connection('c', 'Gamma');
    const groups = [
      { id: 'g', name: 'Work', collapsed: true, connectionIds: ['b', 'a'] },
      { id: 'empty', name: 'Empty', collapsed: false, connectionIds: ['gone'] },
    ];

    const order = [
      { kind: 'group' as const, id: 'g' },
      { kind: 'connection' as const, id: 'c' },
    ];

    const [work, last] = connectionMenuItems([a, b, c], { order, groups }, 'a', actions);

    expect(last).toMatchObject({ kind: 'item', text: 'Gamma' });
    expect(work.kind).toBe('submenu');
    if (work.kind !== 'submenu') return;
    expect(work.text).toBe('Work');
    expect(work.items.map((item) => (item.kind === 'item' ? item.text : item.kind))).toEqual([
      'Beta',
      '✓ Alpha',
    ]);
  });

  it('has no separator before Back Up without saved connections', () => {
    expect(connectionMenuItems([], none, null, actions)[0]).toMatchObject({ text: 'Back Up…' });
  });
});
