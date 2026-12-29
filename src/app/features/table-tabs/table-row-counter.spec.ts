import { signal } from '@angular/core';
import { IpcError } from '@core/ipc/errors/ipc-error';
import { TableView } from '@core/ipc/sessions/browse/table-view';
import { TableRowCount } from '@table-tabs/ipc/table-row-count';
import { TableRowCounter } from '@table-tabs/table-row-counter';

const CANCELLED: IpcError = { kind: 'cancelled' };
const TIMED_OUT: IpcError = { kind: 'timedOut', seconds: 30 };

/** A count the test settles by hand, as the backend would. */
type PendingCount = {
  countId: string;
  view: TableView;
  resolve(rows: number): void;
  reject(error: IpcError): void;
};

describe('TableRowCounter', () => {
  let view: ReturnType<typeof signal<TableView>>;
  let counts: PendingCount[];
  let cancels: string[];
  let counter: TableRowCounter;
  let nextId: number;

  beforeEach(() => {
    view = signal<TableView>({ sort: [], filter: null });
    counts = [];
    cancels = [];
    nextId = 0;
    counter = new TableRowCounter(
      { schema: 'public', table: 'orders' },
      {
        ipc: {
          countRows: (_sessionId, countId, _schema, _table, countedView) =>
            new Promise<TableRowCount>((resolve, reject) => {
              counts.push({
                countId,
                view: countedView,
                resolve: (rows) => resolve({ rows }),
                reject,
              });
            }),
          cancelRowCount: (countId) => {
            cancels.push(countId);
            return Promise.resolve();
          },
        },
        sessionId: () => 'session-1',
        view,
        newCountId: () => `count-${++nextId}`,
      },
    );
  });

  it('counts with the current view and shows the result', async () => {
    view.set({ sort: [], filter: 'total > 3' });
    const done = counter.count();

    expect(counter.counting()).toBe(true);
    expect(counts[0].view.filter).toBe('total > 3');
    counts[0].resolve(42);
    await done;

    expect(counter.rows()).toBe(42);
    expect(counter.counting()).toBe(false);
  });

  it('starts one count at a time', () => {
    void counter.count();
    void counter.count();

    expect(counts).toHaveLength(1);
  });

  it('cancels the running count by its id and goes back to not counted', async () => {
    const done = counter.count();

    await counter.cancel();
    counts[0].reject(CANCELLED);
    await done;

    expect(cancels).toEqual(['count-1']);
    expect(counter.state()).toEqual({ status: 'idle' });
  });

  it('keeps the previous count when a recount is cancelled', async () => {
    const first = counter.count();
    counts[0].resolve(42);
    await first;

    const second = counter.count();
    expect(counter.rows()).toBe(42);
    counts[1].reject(CANCELLED);
    await second;

    expect(counter.state()).toEqual({ status: 'counted', rows: 42 });
  });

  it('says why a count failed', async () => {
    const done = counter.count();
    counts[0].reject(TIMED_OUT);
    await done;

    expect(counter.state()).toEqual({ status: 'failed', error: TIMED_OUT });
  });

  it('drops the count and stops a running one when the filter changes', async () => {
    const done = counter.count();

    counter.reset();
    counts[0].resolve(42);
    await done;

    expect(cancels).toEqual(['count-1']);
    expect(counter.rows()).toBeNull();
  });

  it('counts again after a save only when a count was shown or running', async () => {
    counter.refresh();
    expect(counts).toHaveLength(0);

    const first = counter.count();
    counts[0].resolve(42);
    await first;
    counter.refresh();
    counts[1].resolve(41);
    await Promise.resolve();
    await Promise.resolve();

    expect(counter.rows()).toBe(41);
  });

  it('replaces a running count when a save asks to count again', async () => {
    void counter.count();

    counter.refresh();
    counts[0].resolve(42);
    counts[1].resolve(43);
    await Promise.resolve();
    await Promise.resolve();

    expect(cancels).toEqual(['count-1']);
    expect(counter.rows()).toBe(43);
  });
});
