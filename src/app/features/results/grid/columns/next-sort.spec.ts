import { SortKey } from '@core/ipc/common/sort-key';
import { columnSortStates } from '@results/grid/columns/column-sort-states';
import { nextSort } from '@results/grid/columns/next-sort';

const asc = (column: string): SortKey => ({ column, direction: 'asc' });
const desc = (column: string): SortKey => ({ column, direction: 'desc' });

describe('nextSort', () => {
  it('cycles one column through ascending, descending and unsorted', () => {
    expect(nextSort([], 'a', false)).toEqual([asc('a')]);
    expect(nextSort([asc('a')], 'a', false)).toEqual([desc('a')]);
    expect(nextSort([desc('a')], 'a', false)).toEqual([]);
  });

  it('replaces the whole sort on a plain click', () => {
    expect(nextSort([asc('a'), desc('b')], 'c', false)).toEqual([asc('c')]);
    expect(nextSort([asc('a'), asc('b')], 'b', false)).toEqual([desc('b')]);
  });

  it('adds, changes in place and removes keys with Shift', () => {
    expect(nextSort([asc('a')], 'b', true)).toEqual([asc('a'), asc('b')]);
    expect(nextSort([asc('a'), asc('b')], 'a', true)).toEqual([desc('a'), asc('b')]);
    expect(nextSort([desc('a'), asc('b')], 'a', true)).toEqual([asc('b')]);
  });
});

describe('columnSortStates', () => {
  const columns = ['id', 'a', 'b'].map((name) => ({
    name,
    typeName: 'int4',
    nullable: null,
    isPrimaryKey: false,
  }));

  it('marks sorted columns, with ranks only for several keys', () => {
    expect(columnSortStates(columns, [desc('a')])).toEqual([
      null,
      { direction: 'desc', rank: null },
      null,
    ]);
    expect(columnSortStates(columns, [asc('b'), desc('a')])).toEqual([
      null,
      { direction: 'desc', rank: 2 },
      { direction: 'asc', rank: 1 },
    ]);
  });
});
