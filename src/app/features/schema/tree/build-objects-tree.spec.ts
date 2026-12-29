import { SchemaObjects } from '@schema/ipc/schema-objects';
import { ObjectsState } from '@schema/models/object-item';
import { buildObjectsTree, countObjects } from './build-objects-tree';
import { nodeId } from './node-id';

const objects: SchemaObjects = {
  routines: [
    {
      name: 'add',
      kind: 'function',
      arguments: 'a integer, b integer',
      signature: 'integer, integer',
      returnType: 'integer',
      language: 'sql',
    },
    {
      name: 'add',
      kind: 'function',
      arguments: 'a text',
      signature: 'text',
      returnType: 'text',
      language: 'sql',
    },
    {
      name: 'purge',
      kind: 'procedure',
      arguments: '',
      signature: '',
      returnType: null,
      language: 'plpgsql',
    },
  ],
  sequences: [
    {
      name: 'orders_id_seq',
      dataType: 'bigint',
      increment: '1',
      lastValue: '42',
      ownedBy: 'orders.id',
    },
  ],
  enums: [{ name: 'mood', labels: ['sad', 'ok', 'happy'] }],
  events: [],
};

const loaded = (value: SchemaObjects): ObjectsState => ({ status: 'loaded', objects: value });
const none: ReadonlySet<string> = new Set();

describe('buildObjectsTree', () => {
  it('lists only the groups that have objects, in order, flat for one schema', () => {
    const rows = buildObjectsTree(
      ['public'],
      { public: loaded(objects) },
      { needle: '', expanded: none },
    );

    expect(rows.map((row) => row.label)).toEqual(['Functions', 'Procedures', 'Sequences', 'Types']);
    expect(rows.every((row) => row.depth === 0 && row.type === 'group')).toBe(true);
  });

  it('shows muted details: arguments and return type, data type, label count', () => {
    const open = new Set(
      ['Functions', 'Procedures', 'Sequences', 'Types'].map((g) =>
        nodeId.objectGroup('public', g.toLowerCase()),
      ),
    );
    const rows = buildObjectsTree(
      ['public'],
      { public: loaded(objects) },
      { needle: '', expanded: open },
    );

    const details = rows.map((row) =>
      row.children.map((child) => (child.type === 'object' ? child.detail : '')),
    );
    expect(details).toEqual([
      ['(a integer, b integer) → integer', '(a text) → text'],
      ['()'],
      ['bigint'],
      ['3 labels'],
    ]);
  });

  it('keeps overloads apart by signature, in the id and in the definition request', () => {
    const rows = buildObjectsTree(
      ['public'],
      { public: loaded(objects) },
      { needle: '', expanded: none },
    );
    const [first, second] = rows[0].children;

    expect(first.id).not.toBe(second.id);
    expect(first.type === 'object' && first.object.ref).toEqual({
      kind: 'function',
      name: 'add',
      signature: 'integer, integer',
    });
  });

  it('is collapsed until opened, and open while filtering', () => {
    const states = { public: loaded(objects) };

    expect(buildObjectsTree(['public'], states, { needle: '', expanded: none })[0].expanded).toBe(
      false,
    );
    const filtered = buildObjectsTree(['public'], states, { needle: 'mo', expanded: none });
    expect(filtered.map((row) => row.label)).toEqual(['Types']);
    expect(filtered[0].expanded).toBe(true);
    expect(filtered[0].children[0].segments).toEqual([
      { text: 'mo', match: true },
      { text: 'od', match: false },
    ]);
  });

  it('marks a disabled event in its detail', () => {
    const rows = buildObjectsTree(
      ['app'],
      {
        app: loaded({
          routines: [],
          sequences: [],
          enums: [],
          events: [
            { name: 'a', schedule: 'EVERY 1 DAY', enabled: true },
            { name: 'b', schedule: 'EVERY 1 HOUR', enabled: false },
          ],
        }),
      },
      { needle: '', expanded: none },
    );

    expect(rows[0].children.map((child) => (child.type === 'object' ? child.detail : ''))).toEqual([
      'EVERY 1 DAY',
      'EVERY 1 HOUR · disabled',
    ]);
  });

  it('shows a loading and an error row for the only schema', () => {
    const loading = buildObjectsTree(['public'], {}, { needle: '', expanded: none });
    const failed = buildObjectsTree(
      ['public'],
      { public: { status: 'error' } },
      { needle: '', expanded: none },
    );

    expect(loading[0]).toMatchObject({ type: 'status', status: 'loading' });
    expect(failed[0]).toMatchObject({ type: 'status', status: 'error', schema: 'public' });
  });

  describe('with several schemas', () => {
    const states: Record<string, ObjectsState> = { a: loaded(objects), b: { status: 'error' } };

    it('lists every schema, with counts once loaded and status rows when opened', () => {
      const open = new Set([
        nodeId.objectsSchema('a'),
        nodeId.objectsSchema('b'),
        nodeId.objectsSchema('c'),
      ]);
      const rows = buildObjectsTree(['a', 'b', 'c'], states, { needle: '', expanded: open });

      expect(rows.map((row) => row.type === 'schema' && row.count)).toEqual([
        5,
        undefined,
        undefined,
      ]);
      expect(rows[0].children[0].depth).toBe(1);
      expect(rows[1].children[0]).toMatchObject({ type: 'status', status: 'error' });
      expect(rows[2].children[0]).toMatchObject({ type: 'status', status: 'loading' });
    });

    it('leaves unopened schemas without children', () => {
      const rows = buildObjectsTree(['a', 'b'], states, { needle: '', expanded: none });

      expect(rows.map((row) => row.expanded)).toEqual([false, false]);
      expect(rows[1].children).toEqual([]);
    });

    it('lists only loaded schemas with matches while filtering', () => {
      const rows = buildObjectsTree(['a', 'b', 'c'], states, { needle: 'purge', expanded: none });

      expect(rows.map((row) => row.label)).toEqual(['a']);
      expect(rows[0].type === 'schema' && rows[0].count).toBe(1);
    });
  });
});

describe('countObjects', () => {
  it('adds up every kind', () => {
    expect(countObjects(objects)).toBe(5);
  });
});
