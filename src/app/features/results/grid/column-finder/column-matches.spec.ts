import { columnMatches } from '@results/grid/column-finder/column-matches';
import { firstMatch } from '@results/grid/column-finder/first-match';
import { makeColumn } from '@core/ipc/testing/make-column';

const COLUMNS = ['customer_id', 'id', 'Order_Date', 'paid'].map((name) => makeColumn(name, 'text'));

describe('columnMatches', () => {
  it('matches nothing for an empty query', () => {
    expect(columnMatches(COLUMNS, '  ')).toEqual([]);
  });

  it('lists the columns holding the query in the result order, ignoring case', () => {
    expect(columnMatches(COLUMNS, 'ID')).toEqual([0, 1, 3]);
    expect(columnMatches(COLUMNS, 'order')).toEqual([2]);
  });
});

describe('firstMatch', () => {
  it('lands on the first name that starts with the query', () => {
    expect(firstMatch(COLUMNS, [0, 1, 3], 'id')).toBe(1);
  });

  it('lands on the first match when no name starts with the query', () => {
    expect(firstMatch(COLUMNS, [0, 1, 3], 'd')).toBe(0);
  });
});
