import searchEventFixture from '@core/ipc/testing/fixtures/search-event.json';
import searchSummaryFixture from '@core/ipc/testing/fixtures/search-summary.json';
import { SearchEvent } from './search-event';
import { SearchSummary } from './search-summary';

/** The data search types against what Rust writes (`data_search/fixtures.rs`). */
describe('data search wire fixtures', () => {
  it('SearchEvent', () => {
    const customers = { schema: 'public', table: 'customers' };
    const expected: SearchEvent[] = [
      { kind: 'searching', table: customers, index: 2, total: 14 },
      {
        kind: 'matched',
        table: customers,
        rows: 3,
        more: false,
        filter: `"email" ILIKE '%ann%' ESCAPE '!'`,
      },
      {
        kind: 'skipped',
        table: { schema: 'public', table: 'events' },
        reason: { kind: 'timedOut', seconds: 10 },
      },
      {
        kind: 'skipped',
        table: { schema: 'public', table: 'secrets' },
        reason: {
          kind: 'failed',
          error: {
            kind: 'query',
            message: 'permission denied for table secrets',
            code: '42501',
          },
        },
      },
    ];

    expect(searchEventFixture).toEqual(expected);
  });

  it('SearchSummary', () => {
    const expected: SearchSummary[] = [{ searched: 14, matched: 2, stopped: false }];

    expect(searchSummaryFixture).toEqual(expected);
  });
});
