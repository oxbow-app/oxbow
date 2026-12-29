import { ConnectionConfig } from '@connections/ipc/connection-config';
import { ConnectionGroup } from '@connections/ipc/connection-group';
import { ConnectionLayout, LayoutEntry } from '@connections/ipc/connection-layout';
import { buildConnectionTree } from '@connections/groups/build-connection-tree';
import { ConnectionTree } from '@connections/groups/models/connection-tree';

const connection = (
  id: string,
  name: string,
  extra: Partial<ConnectionConfig> = {},
): ConnectionConfig => ({
  id,
  name,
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
  ...extra,
});

const group = (id: string, connectionIds: string[], collapsed = false): ConnectionGroup => ({
  id,
  name: id.toUpperCase(),
  collapsed,
  connectionIds,
});

const layout = (groups: ConnectionGroup[], order: LayoutEntry[] = []): ConnectionLayout => ({
  order,
  groups,
});

/** The top-level items as names, a group as `NAME[connection names]`. */
const outline = (tree: ConnectionTree): string[] =>
  tree.items.map((item) =>
    item.kind === 'connection'
      ? item.connection.name
      : `${item.node.group.name}[${item.node.connections.map((c) => c.name).join(',')}]`,
  );

describe('buildConnectionTree', () => {
  const local = connection('local', 'Local');
  const prod = connection('prod', 'Producción', { host: 'db.example.com', database: 'shop' });
  const file = connection('file', 'Notes', {
    engine: 'sqlite',
    host: '',
    database: '/Users/me/notes.db',
  });
  const staging = connection('staging', 'Staging', { engine: 'mySql' });
  const all = [local, prod, file, staging];

  const names = (connections: readonly ConnectionConfig[]) =>
    connections.map((candidate) => candidate.name);

  it('lists an older file (no order) with the ungrouped connections first, then each group', () => {
    const tree = buildConnectionTree(all, layout([group('work', ['staging', 'prod'])]), '');

    expect(outline(tree)).toEqual(['Local', 'Notes', 'WORK[Staging,Producción]']);
    expect(names(tree.visible)).toEqual(['Local', 'Notes', 'Staging', 'Producción']);
    expect(tree.filtering).toBe(false);
  });

  it('interleaves connections and groups in the saved order, adding what the order misses at the end', () => {
    const order: LayoutEntry[] = [
      { kind: 'group', id: 'work' },
      { kind: 'connection', id: 'file' },
      { kind: 'connection', id: 'gone' },
      { kind: 'group', id: 'deleted' },
      { kind: 'connection', id: 'file' },
    ];

    const tree = buildConnectionTree(
      all,
      layout([group('work', ['prod']), group('home', [])], order),
      '',
    );

    expect(outline(tree)).toEqual(['WORK[Producción]', 'Notes', 'Local', 'Staging', 'HOME[]']);
    expect(tree.items.map((item) => item.key)).toEqual([
      'group:work',
      'connection:file',
      'connection:local',
      'connection:staging',
      'group:home',
    ]);
  });

  it('keeps folded groups but leaves their connections out of the visible rows', () => {
    const tree = buildConnectionTree(all, layout([group('work', ['prod'], true)]), '');

    expect(tree.items.find((item) => item.kind === 'group')).toMatchObject({
      node: { expanded: false },
    });
    expect(names(tree.visible)).toEqual(['Local', 'Notes', 'Staging']);
  });

  it('skips ids of deleted connections and shows a connection named by two groups only in the first', () => {
    const tree = buildConnectionTree(
      all,
      layout([group('a', ['gone', 'prod']), group('b', ['prod', 'local'])]),
      '',
    );

    expect(outline(tree)).toEqual(['Notes', 'Staging', 'A[Producción]', 'B[Local]']);
  });

  it('matches name, host, database, file path and engine, ignoring case and accents', () => {
    const match = (query: string) => names(buildConnectionTree(all, layout([]), query).visible);

    expect(match('PRODUCCION')).toEqual(['Producción']);
    expect(match('example')).toEqual(['Producción']);
    expect(match('shop')).toEqual(['Producción']);
    expect(match('notes.db')).toEqual(['Notes']);
    expect(match('mysql')).toEqual(['Staging']);
    expect(match('sqlite')).toEqual(['Notes']);
    expect(match('postgresql local')).toEqual(['Local']);
    expect(match('nothing')).toEqual([]);
  });

  it('opens every group with a match while searching and hides the others', () => {
    const groups = [group('work', ['prod', 'staging'], true), group('home', ['local'])];

    const tree = buildConnectionTree(all, layout(groups), 'stag');

    expect(tree.filtering).toBe(true);
    expect(outline(tree)).toEqual(['WORK[Staging]']);
    expect(tree.items[0]).toMatchObject({ node: { expanded: true } });
    expect(names(tree.visible)).toEqual(['Staging']);
  });

  it('does not filter on a blank search', () => {
    expect(buildConnectionTree(all, layout([]), '   ').filtering).toBe(false);
  });
});
