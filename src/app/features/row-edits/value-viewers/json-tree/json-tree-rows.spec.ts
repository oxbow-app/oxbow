import { jsonPath } from '@row-edits/value-viewers/json-tree/json-path';
import { jsonTreeRows } from '@row-edits/value-viewers/json-tree/json-tree-rows';
import { JsonTreeRow } from '@row-edits/value-viewers/json-tree/models/json-tree-row';
import { parseJsonTree } from '@row-edits/value-viewers/json-tree/parse-json-tree';

const TEXT =
  '{"2": "b", "1": "a", "id": 12345678901234567890, "items": [{"name": "Lucía"}, null], "ok": true}';

/** The tree as indented lines: "label preview", children below while open. */
function lines(row: JsonTreeRow | null): string[] {
  if (row === null) {
    return [];
  }
  const own = `${'  '.repeat(row.depth)}${row.label} ${row.preview}`;
  return [own, ...(row.expanded ? row.children.flatMap(lines) : [])];
}

describe('parseJsonTree', () => {
  it('keeps the written key order and numbers beyond the safe range', () => {
    const root = parseJsonTree(TEXT);

    expect(root?.kind === 'object' && root.entries.map(({ key }) => key)).toEqual([
      '2',
      '1',
      'id',
      'items',
      'ok',
    ]);
    expect(root?.kind === 'object' && root.entries[2].node).toEqual({
      kind: 'number',
      text: '12345678901234567890',
    });
  });

  it('reads escapes in strings and refuses what is not JSON', () => {
    expect(parseJsonTree('"a\\"b\\u00e9"')).toEqual({
      kind: 'string',
      text: '"a\\"b\\u00e9"',
      value: 'a"bé',
    });
    expect(parseJsonTree('{"a": 1,}')).toBeNull();
    expect(parseJsonTree('[1] 2')).toBeNull();
    expect(parseJsonTree('nul')).toBeNull();
  });
});

describe('jsonPath', () => {
  it('writes plain keys with dots, indexes and other keys in brackets', () => {
    expect(jsonPath([])).toBe('$');
    expect(jsonPath(['items', 0, 'name'])).toBe('$.items[0].name');
    expect(jsonPath(['first name', '2'])).toBe('$["first name"]["2"]');
  });
});

describe('jsonTreeRows', () => {
  const root = parseJsonTree(TEXT)!;

  it('opens the root and its members at first', () => {
    expect(lines(jsonTreeRows(root, { expanded: new Map(), query: '' }))).toEqual([
      '$ {5}',
      '  2 "b"',
      '  1 "a"',
      '  id 12345678901234567890',
      '  items [2]',
      '    [0] {1}',
      '    [1] null',
      '  ok true',
    ]);
  });

  it('opens and closes the nodes the user toggled', () => {
    const expanded = new Map([
      ['$.items', false],
      ['$.items[0]', true],
    ]);

    expect(lines(jsonTreeRows(root, { expanded, query: '' }))).toContain('  items [2]');
    expect(lines(jsonTreeRows(root, { expanded, query: '' }))).not.toContain('    [1] null');
  });

  it('keeps the matches and the path to them, opened', () => {
    const tree = jsonTreeRows(root, { expanded: new Map([['$.items', false]]), query: 'lucía' });

    expect(lines(tree)).toEqual(['$ {5}', '  items [2]', '    [0] {1}', '      name "Lucía"']);
    expect(tree?.children[0].children[0].children[0]).toMatchObject({
      id: '$.items[0].name',
      match: true,
    });
  });

  it('has nothing to show when no key or value matches', () => {
    expect(jsonTreeRows(root, { expanded: new Map(), query: 'nowhere' })).toBeNull();
  });
});
