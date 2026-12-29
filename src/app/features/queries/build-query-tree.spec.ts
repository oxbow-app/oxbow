import { QueryFolder } from '@queries/ipc/query-folder';
import { SavedQuery } from '@queries/ipc/saved-query';
import { QueryTree } from '@queries/models/query-tree';
import { buildQueryTree } from './build-query-tree';
import { moveInQueryTree } from './move-in-query-tree';
import { stepInQueryTree } from './step-in-query-tree';

const folder = (id: string, collapsed = false): QueryFolder => ({ id, name: id, collapsed });
const query = (id: string, folderId: string | null): SavedQuery => ({
  id,
  connectionId: 'c1',
  name: id,
  sql: '',
  updatedAtMs: 1,
  folderId,
});
/** The rows as shown: `A[q3 q1]` for a folder, `q2` for a loose query. */
const shown = (tree: QueryTree): string[] =>
  tree.map((item) =>
    item.kind === 'folder'
      ? `${item.id}[${item.node.queries.map((q) => q.id).join(' ')}]`
      : item.id,
  );

const folders = [folder('A'), folder('B', true)];
const queries = [query('q4', null), query('q3', 'A'), query('q2', null), query('q1', 'A')];

describe('buildQueryTree', () => {
  it('lists the folders, then the loose queries, as sorted', () => {
    const tree = buildQueryTree(folders, queries, null, false);

    expect(shown(tree)).toEqual(['A[q3 q1]', 'B[]', 'q4', 'q2']);
    expect(tree.flatMap((item) => (item.kind === 'folder' ? [item.node.expanded] : []))).toEqual([
      true,
      false,
    ]);
  });

  it('follows the own order, mixing folders and loose queries, new ones first', () => {
    const order = ['q2', 'B', 'gone', 'A', 'q1', 'q3'];

    expect(shown(buildQueryTree(folders, queries, order, false))).toEqual([
      'q4',
      'q2',
      'B[]',
      'A[q1 q3]',
    ]);
  });

  it('lists a query of an unknown folder as loose', () => {
    expect(shown(buildQueryTree([], [query('q1', 'gone')], null, false))).toEqual(['q1']);
  });

  it('shows only folders with matches while searching, opened', () => {
    const tree = buildQueryTree([folder('A', true), folder('B')], [query('q1', 'A')], null, true);

    expect(shown(tree)).toEqual(['A[q1]']);
    expect(tree[0].kind === 'folder' && tree[0].node.expanded).toBe(true);
  });
});

describe('moveInQueryTree', () => {
  const tree = buildQueryTree(folders, queries, null, false);

  it('puts a query in a folder, out of it, and elsewhere in its own', () => {
    const place = (id: string, groupId: string | null, index: number) =>
      moveInQueryTree(tree, { kind: 'item', placement: { id, groupId, index } });

    expect(place('q2', 'A', 1)).toEqual(['A', 'q3', 'q2', 'q1', 'B', 'q4']);
    expect(place('q2', 'A', Number.MAX_SAFE_INTEGER)).toEqual(['A', 'q3', 'q1', 'q2', 'B', 'q4']);
    expect(place('q3', null, 0)).toEqual(['q3', 'A', 'q1', 'B', 'q4', 'q2']);
    expect(place('q3', 'A', 1)).toEqual(['A', 'q1', 'q3', 'B', 'q4', 'q2']);
  });

  it('moves a folder with its queries', () => {
    expect(moveInQueryTree(tree, { kind: 'group', placement: { id: 'A', to: 2 } })).toEqual([
      'B',
      'q4',
      'A',
      'q3',
      'q1',
      'q2',
    ]);
  });
});

describe('stepInQueryTree', () => {
  const tree = buildQueryTree(folders, queries, null, false);

  it('goes one place among the siblings, and nowhere at either end', () => {
    expect(stepInQueryTree(tree, 'B', 1)).toEqual({ kind: 'group', placement: { id: 'B', to: 2 } });
    expect(stepInQueryTree(tree, 'q4', -1)).toEqual({
      kind: 'item',
      placement: { id: 'q4', groupId: null, index: 1 },
    });
    expect(stepInQueryTree(tree, 'q1', -1)).toEqual({
      kind: 'item',
      placement: { id: 'q1', groupId: 'A', index: 0 },
    });
    expect(stepInQueryTree(tree, 'q3', -1)).toBeNull();
    expect(stepInQueryTree(tree, 'A', -1)).toBeNull();
    expect(stepInQueryTree(tree, 'q2', 1)).toBeNull();
  });
});
