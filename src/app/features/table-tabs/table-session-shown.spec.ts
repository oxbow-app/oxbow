import { IpcError } from '@core/ipc/errors/ipc-error';
import { QueryEvent, StartedRun } from '@core/ipc/sessions/run/query-run-start';
import { QueryRun } from '@core/ipc/sessions/run/query-run';
import { makeColumn } from '@core/ipc/testing/make-column';
import { NO_ROW_COUNTS } from '@table-tabs/testing/no-row-counts';
import { TableSession } from './table-session';

const STARTED: StartedRun = {
  summary: {
    rowsReturned: 0,
    rowsAffected: null,
    elapsedMs: 2,
    timeZone: 'UTC',
    stoppedEarly: false,
    messages: [],
  },
  pageSize: 100,
  offset: 0,
  rowsBuffered: null,
  truncated: false,
  atMemoryLimit: false,
  fetchMore: null,
  hasMore: false,
  stableOrder: true,
  keyColumns: ['id'],
  editable: true,
  editTarget: null,
  columnSources: [],
  resultId: null,
  changesSchema: false,
  sorter: null,
  loader: {
    buffered: false,
    load: (offset: number) => Promise.resolve({ rows: [], hasMore: false, offset }),
    release: () => Promise.resolve(),
  },
};

/** A browse the test finishes by hand: columns first, then success or failure. */
type PendingBrowse = {
  run: QueryRun;
  sendColumns: () => void;
  succeed: () => void;
  fail: (error: IpcError) => void;
};

describe('TableSession shown run', () => {
  let browses: PendingBrowse[];
  let session: TableSession;

  function pendingBrowse(): QueryRun {
    let emit: (event: QueryEvent) => void = () => undefined;
    let succeed: (started: StartedRun) => void = () => undefined;
    let fail: (error: IpcError) => void = () => undefined;
    const run = new QueryRun(
      (onEvent) => {
        emit = onEvent;
        return new Promise<StartedRun>((resolve, reject) => {
          succeed = resolve;
          fail = reject;
        });
      },
      () => Promise.resolve(),
    );
    browses.push({
      run,
      sendColumns: () => emit({ kind: 'columns', columns: [makeColumn('id', 'int8')] }),
      succeed: () => succeed(STARTED),
      fail: (error) => fail(error),
    });
    return run;
  }

  beforeEach(() => {
    browses = [];
    session = new TableSession(
      { schema: 'public', table: 'orders' },
      {
        ipc: {
          browseTable: () => pendingBrowse(),
        },
        edits: {
          applyEdits: () => Promise.resolve({ rowsAffected: 0 }),
          previewEdits: () => Promise.resolve([]),
        },
        pageSize: () => 100,
        sessionId: () => 'session-1',
        updateTimeZone: () => undefined,
        rememberFilter: () => undefined,
        ...NO_ROW_COUNTS,
      },
    );
  });

  async function loadFirstPage(): Promise<void> {
    session.open();
    browses[0].sendColumns();
    browses[0].succeed();
    await browses[0].run.finished;
    // The grid reads it all along; a linked signal only follows the runs it has seen.
    expect(session.shown()?.run).toBe(browses[0].run);
  }

  it('shows nothing before the first columns arrive, then the streaming first run', () => {
    session.open();
    expect(session.shown()).toBeNull();

    browses[0].sendColumns();

    expect(session.shown()?.run).toBe(browses[0].run);
  });

  it('keeps showing the previous run while a new sort or filter loads', async () => {
    await loadFirstPage();

    session.filterBy('total > 20');
    browses[1].sendColumns();

    expect(session.run()).toBe(browses[1].run);
    expect(session.shown()?.run).toBe(browses[0].run);
    expect(session.refreshing()).toBe(true);
  });

  it('switches to the new run, with its view, once it succeeded', async () => {
    await loadFirstPage();
    const firstView = session.shownView();

    session.sortBy([{ column: 'total', direction: 'desc' }]);
    browses[1].sendColumns();
    browses[1].succeed();
    await browses[1].run.finished;

    expect(session.shown()?.run).toBe(browses[1].run);
    expect(session.refreshing()).toBe(false);
    expect(session.shownView()).not.toBe(firstView);
    expect(session.shownView()?.sort).toEqual([{ column: 'total', direction: 'desc' }]);
  });

  it('keeps the same view when only refreshing', async () => {
    await loadFirstPage();
    const firstView = session.shownView();

    session.refresh();
    browses[1].sendColumns();
    browses[1].succeed();
    await browses[1].run.finished;

    expect(session.shown()?.run).toBe(browses[1].run);
    expect(session.shownView()).toBe(firstView);
  });

  it('keeps the previous run when the new one fails, and stops refreshing', async () => {
    await loadFirstPage();

    session.filterBy('nope');
    browses[1].fail({ kind: 'timedOut', seconds: 30 });
    await browses[1].run.finished;

    expect(session.run()?.status()).toBe('failed');
    expect(session.shown()?.run).toBe(browses[0].run);
    expect(session.refreshing()).toBe(false);
  });

  it('shows no run when the very first load fails', async () => {
    session.open();
    browses[0].fail({ kind: 'timedOut', seconds: 30 });
    await browses[0].run.finished;

    expect(session.shown()).toBeNull();
    expect(session.run()?.status()).toBe('failed');
  });
});
