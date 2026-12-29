import { SearchMatch } from '@data-search/models/search-findings';
import { MatchRowsPipe } from './match-rows.pipe';

describe('MatchRowsPipe', () => {
  const match = (rows: number, more: boolean): SearchMatch => ({
    table: { schema: 'public', table: 'orders' },
    rows,
    more,
    filter: '"note" = \'x\'',
  });
  const pipe = new MatchRowsPipe();

  it('counts one row and several rows', () => {
    expect(pipe.transform(match(1, false))).toBe('1 row');
    expect(pipe.transform(match(12, false))).toBe('12 rows');
  });

  it('marks a count that stopped at the cap', () => {
    expect(pipe.transform(match(1000, true))).toBe('1,000+ rows');
  });
});
