import { TestBed } from '@angular/core/testing';
import { SessionStateService } from '@session/session-state.service';
import { FilterHistoryService, MAX_RECENT_FILTERS } from './filter-history.service';

const ORDERS = { schema: 'public', table: 'orders' };

describe('FilterHistoryService', () => {
  let connectionId: string | null;
  let history: FilterHistoryService;

  beforeEach(() => {
    localStorage.clear();
    connectionId = 'connection-1';
    TestBed.configureTestingModule({
      providers: [
        {
          provide: SessionStateService,
          useValue: { connection: () => (connectionId === null ? null : { id: connectionId }) },
        },
      ],
    });
    history = TestBed.inject(FilterHistoryService);
  });

  it('lists the most recent filter first', () => {
    history.remember(ORDERS, 'id > 1');
    history.remember(ORDERS, 'total > 20');

    expect(history.recent(ORDERS)).toEqual(['total > 20', 'id > 1']);
  });

  it('moves a filter used again to the top without repeating it', () => {
    history.remember(ORDERS, 'a = 1');
    history.remember(ORDERS, 'b = 2');
    history.remember(ORDERS, ' a = 1 ');

    expect(history.recent(ORDERS)).toEqual(['a = 1', 'b = 2']);
  });

  it('forgets one filter and keeps the rest in order', () => {
    history.remember(ORDERS, 'a = 1');
    history.remember(ORDERS, 'b = 2');
    history.remember(ORDERS, 'c = 3');

    history.forget(ORDERS, 'b = 2');

    expect(history.recent(ORDERS)).toEqual(['c = 3', 'a = 1']);
  });

  it('keeps the latest ten', () => {
    for (let i = 0; i < MAX_RECENT_FILTERS + 3; i++) {
      history.remember(ORDERS, `id = ${i}`);
    }

    const recent = history.recent(ORDERS);
    expect(recent).toHaveLength(MAX_RECENT_FILTERS);
    expect(recent[0]).toBe(`id = ${MAX_RECENT_FILTERS + 2}`);
  });

  it('keeps a list per connection, schema and table', () => {
    history.remember(ORDERS, 'id > 1');

    expect(history.recent({ schema: 'public', table: 'customers' })).toEqual([]);
    expect(history.recent({ schema: 'other', table: 'orders' })).toEqual([]);
    connectionId = 'connection-2';
    expect(history.recent(ORDERS)).toEqual([]);
  });

  it('remembers nothing without a connection, and ignores broken stored data', () => {
    connectionId = null;
    history.remember(ORDERS, 'id > 1');
    expect(history.recent(ORDERS)).toEqual([]);

    connectionId = 'connection-1';
    history.remember(ORDERS, 'id > 1');
    const [key] = Object.keys(localStorage);
    localStorage.setItem(key, '{not json');
    expect(history.recent(ORDERS)).toEqual([]);
    localStorage.setItem(key, JSON.stringify(['ok', 3, null]));
    expect(history.recent(ORDERS)).toEqual(['ok']);
  });
});
