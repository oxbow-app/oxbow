import { firstKeyword } from './first-keyword';

describe('firstKeyword', () => {
  it('upper-cases the first word', () => {
    expect(firstKeyword('select * from orders')).toBe('SELECT');
    expect(firstKeyword('Update orders set paid = true')).toBe('UPDATE');
  });

  it('skips whitespace, comments and parentheses', () => {
    expect(firstKeyword('\n  -- the totals\n/* by day */ (select 1)')).toBe('SELECT');
    expect(firstKeyword('# mysql comment\ninsert into t values (1)')).toBe('INSERT');
  });

  it('says SQL when there is no keyword', () => {
    expect(firstKeyword('')).toBe('SQL');
    expect(firstKeyword('-- only a comment')).toBe('SQL');
    expect(firstKeyword('42')).toBe('SQL');
  });
});
