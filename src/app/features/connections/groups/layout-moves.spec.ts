import { ConnectionConfig } from '@connections/ipc/connection-config';
import { ConnectionGroup } from '@connections/ipc/connection-group';
import { ConnectionLayout, LayoutEntry } from '@connections/ipc/connection-layout';
import { addGroup } from '@connections/groups/add-group';
import { buildConnectionTree } from '@connections/groups/build-connection-tree';
import { moveGroup } from '@connections/groups/move-group';
import { moveItem } from '@connections/groups/move-item';
import { normalizeLayout } from '@connections/groups/normalize-layout';
import { placeConnection } from '@connections/groups/place-connection';
import { removeGroup } from '@connections/groups/remove-group';
import { stepMove } from '@connections/groups/step-move';

const group = (id: string, connectionIds: string[]): ConnectionGroup => ({
  id,
  name: id,
  collapsed: false,
  connectionIds,
});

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

const c = (id: string): LayoutEntry => ({ kind: 'connection', id });
const g = (id: string): LayoutEntry => ({ kind: 'group', id });

describe('moveItem', () => {
  it('moves an item without touching the original', () => {
    const items = ['a', 'b', 'c'];

    expect(moveItem(items, 0, 2)).toEqual(['b', 'c', 'a']);
    expect(moveItem(items, 2, 0)).toEqual(['c', 'a', 'b']);
    expect(items).toEqual(['a', 'b', 'c']);
  });

  it('ignores indexes off the list', () => {
    expect(moveItem(['a', 'b'], 0, 5)).toEqual(['a', 'b']);
  });
});

describe('normalizeLayout', () => {
  const connections = ['a', 'b', 'c', 'd'].map(connection);

  it('loads an older file (no order) with the ungrouped connections first, then the groups', () => {
    const older: ConnectionLayout = { order: [], groups: [group('g', ['b']), group('h', [])] };

    expect(normalizeLayout(connections, older).order).toEqual([
      c('a'),
      c('c'),
      c('d'),
      g('g'),
      g('h'),
    ]);
  });

  it('keeps the saved order, drops what is gone or grouped, and appends what it misses', () => {
    const layout: ConnectionLayout = {
      order: [g('h'), c('b'), c('gone'), c('c'), g('h'), g('gone')],
      groups: [group('g', ['b', 'gone']), group('h', ['b'])],
    };

    expect(normalizeLayout(connections, layout)).toEqual({
      order: [g('h'), c('c'), c('a'), c('d'), g('g')],
      groups: [group('g', ['b']), group('h', [])],
    });
  });
});

describe('placeConnection', () => {
  const layout: ConnectionLayout = {
    order: [c('x'), g('g'), c('y'), g('h')],
    groups: [group('g', ['a', 'b']), group('h', ['z'])],
  };

  it('moves a connection from one group into another at an index', () => {
    expect(placeConnection(layout, 'a', 'h', 0).groups).toEqual([
      group('g', ['b']),
      group('h', ['a', 'z']),
    ]);
  });

  it('reorders inside the same group and clamps the index', () => {
    expect(placeConnection(layout, 'a', 'g', 99).groups[0]).toEqual(group('g', ['b', 'a']));
  });

  it('takes a connection out of its group to a place between top-level items', () => {
    const next = placeConnection(layout, 'z', null, 2);

    expect(next.order).toEqual([c('x'), g('g'), c('z'), c('y'), g('h')]);
    expect(next.groups[1]).toEqual(group('h', []));
    expect(next.groups[0]).toBe(layout.groups[0]);
    expect(layout.groups[1].connectionIds).toEqual(['z']);
  });

  it('puts a top-level connection into a group, leaving the order', () => {
    expect(placeConnection(layout, 'y', 'g', 0)).toEqual({
      order: [c('x'), g('g'), g('h')],
      groups: [group('g', ['y', 'a', 'b']), group('h', ['z'])],
    });
  });

  it('reorders the top level, counting the places without the connection', () => {
    expect(placeConnection(layout, 'x', null, 3).order).toEqual([g('g'), c('y'), g('h'), c('x')]);
  });
});

describe('moveGroup', () => {
  it('moves a group among the top-level items, past connections', () => {
    const layout: ConnectionLayout = { order: [c('x'), g('g'), c('y')], groups: [group('g', [])] };

    expect(moveGroup(layout, 'g', 2).order).toEqual([c('x'), c('y'), g('g')]);
    expect(moveGroup(layout, 'g', 0).order).toEqual([g('g'), c('x'), c('y')]);
    expect(moveGroup(layout, 'g', 9).order).toEqual(layout.order);
  });
});

describe('addGroup and removeGroup', () => {
  const layout: ConnectionLayout = { order: [c('x'), c('y'), g('g')], groups: [group('g', ['a'])] };

  it('puts a new empty group at the end', () => {
    expect(addGroup(layout, group('n', []), null).order).toEqual([c('x'), c('y'), g('g'), g('n')]);
  });

  it('puts a group made from a top-level connection in its place, holding it', () => {
    expect(addGroup(layout, group('n', []), 'y')).toEqual({
      order: [c('x'), g('n'), g('g')],
      groups: [group('g', ['a']), group('n', ['y'])],
    });
  });

  it('leaves the connections of a deleted group where the group was', () => {
    expect(removeGroup({ ...layout, order: [c('x'), g('g'), c('y')] }, 'g')).toEqual({
      order: [c('x'), c('a'), c('y')],
      groups: [],
    });
  });
});

describe('stepMove', () => {
  const connections = ['a', 'b', 'x', 'y'].map(connection);
  const tree = buildConnectionTree(
    connections,
    { order: [c('x'), g('g'), c('y')], groups: [group('g', ['a', 'b'])] },
    '',
  );

  it('moves top-level connections and groups alike among the top-level items', () => {
    expect(stepMove(tree, c('x'), 1)).toEqual({
      kind: 'item',
      placement: { id: 'x', groupId: null, index: 1 },
    });
    expect(stepMove(tree, g('g'), 1)).toEqual({ kind: 'group', placement: { id: 'g', to: 2 } });
    expect(stepMove(tree, c('y'), -1)).toEqual({
      kind: 'item',
      placement: { id: 'y', groupId: null, index: 1 },
    });
  });

  it('moves a connection inside its group', () => {
    expect(stepMove(tree, c('b'), -1)).toEqual({
      kind: 'item',
      placement: { id: 'b', groupId: 'g', index: 0 },
    });
  });

  it('is nothing at either end and while searching', () => {
    expect(stepMove(tree, c('x'), -1)).toBeNull();
    expect(stepMove(tree, c('y'), 1)).toBeNull();
    expect(stepMove(tree, c('b'), 1)).toBeNull();
    const searching = buildConnectionTree(connections, { order: [], groups: [] }, 'x');
    expect(stepMove(searching, c('x'), 1)).toBeNull();
  });
});
