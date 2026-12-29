import { TestBed } from '@angular/core/testing';
import { Channel, InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { QueryEvent } from '@core/ipc/sessions/run/query-run-start';
import { BrowseResult } from '@core/ipc/sessions/browse/browse-result';
import { QuerySummary } from '@core/ipc/sessions/run/query-summary';
import { Row } from '@core/ipc/common/row';
import { RunResult } from '@core/ipc/sessions/run/run-result';
import { TableView } from '@core/ipc/sessions/browse/table-view';
import { QueryRun } from '@core/ipc/sessions/run/query-run';
import { SchemaTree } from '@core/ipc/sessions/schema/schema-tree';
import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';

const columns: ColumnMeta[] = [
  { name: 'id', typeName: 'int8', nullable: null, isPrimaryKey: false },
];

const summaryFields = {
  rowsAffected: null,
  elapsedMs: 3,
  timeZone: null,
  stoppedEarly: false,
  messages: [],
};

const summary = (rowsReturned: number): QuerySummary => ({ rowsReturned, ...summaryFields });

/** What `run_statement` resolves with for a result of `rowsBuffered` rows. */
const runResult = (rowsBuffered: number, extra: Partial<RunResult> = {}): RunResult => ({
  ...summaryFields,
  rowsReturned: rowsBuffered,
  resultId: 'result-1',
  changesSchema: false,
  rowsBuffered,
  truncated: false,
  canFetchMore: false,
  atMemoryLimit: false,
  pageSize: 100,
  editTarget: null,
  columnSources: [],
  ...extra,
});

const browseResult = (rowsReturned: number, extra: Partial<BrowseResult> = {}): BrowseResult => ({
  ...summaryFields,
  rowsReturned,
  hasMore: false,
  offset: 0,
  pageSize: 100,
  stableOrder: true,
  keyColumns: ['id'],
  editable: true,
  firstKey: null,
  lastKey: null,
  ...extra,
});

/** Rows with ids `from` to `to - 1`. */
const rowsBetween = (from: number, to: number): Row[] =>
  Array.from({ length: to - from }, (_, index) => [{ type: 'int', value: from + index }]);

/** The channel `run_statement` received, as the Rust side would see it. */
function channelOf(args: InvokeArgs | undefined): Channel<QueryEvent> {
  return (args as { onEvent: Channel<QueryEvent> }).onEvent;
}

describe('SessionsIpcService', () => {
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let ipc: SessionsIpcService;

  beforeEach(() => {
    calls = [];
    ipc = TestBed.inject(SessionsIpcService);
  });

  afterEach(() => clearMocks());

  function respond(handler: (cmd: string, args: InvokeArgs | undefined) => unknown): void {
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return handler(cmd, args);
    });
  }

  it('opens a session for a saved connection', async () => {
    respond(() => 'session-1');

    await expect(ipc.open('c1')).resolves.toBe('session-1');
    expect(calls).toEqual([{ cmd: 'open_session', args: { connectionId: 'c1' } }]);
  });

  it('lists the databases of the server', async () => {
    const databases = [{ name: 'oxbow', isSystem: false, isCurrent: true }];
    respond(() => databases);

    await expect(ipc.listDatabases('session-1')).resolves.toEqual(databases);
    expect(calls).toEqual([{ cmd: 'list_databases', args: { sessionId: 'session-1' } }]);
  });

  it('switches database and resolves with the new session id', async () => {
    respond(() => 'session-2');

    await expect(ipc.switchDatabase('session-1', 'other')).resolves.toBe('session-2');
    expect(calls).toEqual([
      { cmd: 'switch_database', args: { sessionId: 'session-1', database: 'other' } },
    ]);
  });

  it('closes a session', async () => {
    respond(() => null);

    await ipc.close('session-1');

    expect(calls).toEqual([{ cmd: 'close_session', args: { sessionId: 'session-1' } }]);
  });

  describe('a result paused at the cap', () => {
    function pausedRun(fetchAnswer: () => unknown) {
      respond((cmd, args) => {
        if (cmd === 'run_statement') {
          const channel = channelOf(args);
          channel.onmessage({ kind: 'columns', columns });
          channel.onmessage({ kind: 'rows', rows: rowsBetween(0, 100) });
          return runResult(10000, { truncated: true, canFetchMore: true });
        }
        if (cmd === 'fetch_more') {
          channelOf(args).onmessage({ kind: 'progress', bufferedRows: 15000 });
          return fetchAnswer();
        }
        if (cmd === 'sort_result') {
          return (args as { sort: unknown }).sort;
        }
        return { rows: rowsBetween(0, 100), offset: 0, pageSize: 100, hasMore: true };
      });
      return ipc.runStatement('session-1', 'select * from big');
    }

    it('fetches more rows from the same result and counts them', async () => {
      const run = pausedRun(() => ({ rowsBuffered: 20000, truncated: true, canFetchMore: true }));
      await run.finished;
      expect(run.canFetchMore()).toBe(true);

      await run.fetchMore(10000);

      const fetch = calls.find((call) => call.cmd === 'fetch_more')!;
      expect(fetch.args).toMatchObject({ resultId: 'result-1', rows: 10000 });
      expect(run.rowsBuffered()).toBe(20000);
      expect(run.pageCount()).toBe(200);
      expect(run.canFetchMore()).toBe(true);
      expect(run.fetchingMore()).toBe(false);
    });

    it('reports a fetch that stopped at the memory limit', async () => {
      const run = pausedRun(() => ({
        rowsBuffered: 10000,
        truncated: true,
        canFetchMore: true,
        atMemoryLimit: true,
      }));
      await run.finished;
      expect(run.atMemoryLimit()).toBe(false);

      await run.fetchMore(null);

      expect(run.atMemoryLimit()).toBe(true);
      expect(run.rowsBuffered()).toBe(10000);
      expect(run.canFetchMore()).toBe(true);
    });

    it('fetches every remaining row and then can fetch no more', async () => {
      const run = pausedRun(() => ({ rowsBuffered: 23456, truncated: false, canFetchMore: false }));
      await run.finished;

      await run.fetchMore(null);

      expect(calls.find((call) => call.cmd === 'fetch_more')!.args).toMatchObject({ rows: null });
      expect(run.rowsBuffered()).toBe(23456);
      expect(run.truncated()).toBe(false);
      expect(run.canFetchMore()).toBe(false);
    });

    it('reloads the page shown after a fetch, which sorts the new rows in', async () => {
      const run = pausedRun(() => ({ rowsBuffered: 20000, truncated: true, canFetchMore: true }));
      await run.finished;
      await run.sortBy([{ column: 'id', direction: 'desc' }]);
      const pagesBefore = calls.filter((call) => call.cmd === 'fetch_page').length;

      await run.fetchMore(10000);

      expect(calls.filter((call) => call.cmd === 'fetch_page').length).toBe(pagesBefore + 1);
      expect(run.sort()).toEqual([{ column: 'id', direction: 'desc' }]);
    });

    it('keeps the rows read before a fetch failed and says why', async () => {
      const run = pausedRun(() => {
        throw { kind: 'transport', message: 'gone' };
      });
      await run.finished;

      await run.fetchMore(10000);

      expect(run.fetchMoreError()).toBeDefined();
      expect(run.rowsBuffered()).toBe(15000);
      expect(run.fetchingMore()).toBe(false);
    });
  });

  it('streams columns and the first page into the run signals', async () => {
    respond((_cmd, args) => {
      const channel = channelOf(args);
      channel.onmessage({ kind: 'columns', columns });
      channel.onmessage({ kind: 'rows', rows: [[{ type: 'int', value: 1 }]] });
      channel.onmessage({ kind: 'rows', rows: [[{ type: 'int', value: '9007199254740993' }]] });
      return runResult(2);
    });

    const run = ipc.runStatement('session-1', 'select id from items');
    expect(run.status()).toBe('running');
    await run.finished;

    expect(run.status()).toBe('succeeded');
    expect(run.columns()).toEqual(columns);
    expect(run.rows()).toEqual([
      [{ type: 'int', value: 1 }],
      [{ type: 'int', value: '9007199254740993' }],
    ]);
    expect(run.summary()).toEqual(summary(2));
    expect(run.error()).toBeUndefined();
    // Editor results are read-only: an arbitrary SELECT has no single table to write back to.
    expect(run.editable()).toBe(false);
    expect(run.keyColumns()).toEqual([]);
    expect(run.pageCount()).toBe(1);
    expect(run.hasNext()).toBe(false);
    expect(run.hasPrevious()).toBe(false);
    expect(run.rangeStart()).toBe(1);
    expect(run.rangeEnd()).toBe(2);
  });

  it('sends the statement, its parameters and a channel', async () => {
    respond(() => runResult(0));

    await ipc.runStatement('session-1', 'select $1', [{ type: 'text', value: 'a' }]).finished;

    const args = calls[0].args as Record<string, unknown>;
    expect(calls[0].cmd).toBe('run_statement');
    expect(args['sessionId']).toBe('session-1');
    expect(args['sql']).toBe('select $1');
    expect(args['params']).toEqual([{ type: 'text', value: 'a' }]);
    expect(args['pageSize']).toBeUndefined();
    expect(args['onEvent']).toBeInstanceOf(Channel);
  });

  it('asks for the page size it was given', async () => {
    respond(() => runResult(0, { pageSize: 25 }));

    const run = ipc.runStatement('session-1', 'select 1', [], 25);
    await run.finished;

    expect((calls[0].args as Record<string, unknown>)['pageSize']).toBe(25);
    expect(run.pageSize()).toBe(25);
  });

  it('waits for first-page rows delivered after the command resolved', async () => {
    let channel: Channel<QueryEvent> | undefined;
    respond((_cmd, args) => {
      channel = channelOf(args);
      return runResult(1);
    });

    const run = ipc.runStatement('session-1', 'select 1');
    await Promise.resolve();
    await Promise.resolve();
    expect(run.status()).toBe('running');

    channel?.onmessage({ kind: 'rows', rows: [[{ type: 'null' }]] });
    await run.finished;

    expect(run.status()).toBe('succeeded');
  });

  it('ends as failed with the typed error', async () => {
    const error = { kind: 'query', message: 'syntax error', code: '42601' };
    respond(() => Promise.reject(error));

    const run = ipc.runStatement('session-1', 'selec 1');
    await run.finished;

    expect(run.status()).toBe('failed');
    expect(run.error()).toEqual(error);
  });

  it('ends as cancelled when the server cancelled the statement', async () => {
    respond((cmd) => (cmd === 'run_statement' ? Promise.reject({ kind: 'cancelled' }) : null));

    const run = ipc.runStatement('session-1', 'select pg_sleep(10)');
    await run.cancel();
    await run.finished;

    expect(calls.map((call) => call.cmd)).toEqual(['run_statement', 'cancel_statement']);
    expect(calls[1].args).toEqual({ sessionId: 'session-1' });
    expect(run.status()).toBe('cancelled');
  });

  describe('paging a buffered result', () => {
    /** A 250-row result: the first 100 stream in, the rest is served by `fetch_page`. */
    function bufferedRun(extra: Partial<RunResult> = {}): QueryRun {
      respond((cmd, args) => {
        if (cmd === 'run_statement') {
          const channel = channelOf(args);
          channel.onmessage({ kind: 'columns', columns });
          channel.onmessage({ kind: 'rows', rows: rowsBetween(0, 100) });
          channel.onmessage({ kind: 'progress', bufferedRows: 250 });
          return runResult(250, extra);
        }
        if (cmd === 'fetch_page') {
          const { offset, pageSize } = args as { offset: number; pageSize: number };
          const end = Math.min(250, offset + pageSize);
          return { rows: rowsBetween(offset, end), offset, pageSize, hasMore: end < 250 };
        }
        return null;
      });
      return ipc.runStatement('session-1', 'select * from big');
    }

    it('holds only the first page and counts the pages exactly', async () => {
      const run = bufferedRun();
      await run.finished;

      expect(run.rows()).toHaveLength(100);
      expect(run.rowsBuffered()).toBe(250);
      expect(run.pageCount()).toBe(3);
      expect(run.pageIndex()).toBe(0);
      expect(run.hasNext()).toBe(true);
      expect(run.hasPrevious()).toBe(false);
      expect([run.rangeStart(), run.rangeEnd()]).toEqual([1, 100]);
    });

    it('moves forward and back by fetching one page from the buffer', async () => {
      const run = bufferedRun();
      await run.finished;

      await run.nextPage();

      expect(calls.at(-1)).toEqual({
        cmd: 'fetch_page',
        args: { resultId: 'result-1', offset: 100, pageSize: 100 },
      });
      expect(run.rows()).toEqual(rowsBetween(100, 200));
      expect(run.pageIndex()).toBe(1);
      expect([run.rangeStart(), run.rangeEnd()]).toEqual([101, 200]);

      await run.previousPage();

      expect(run.rows()).toEqual(rowsBetween(0, 100));
      expect(run.hasPrevious()).toBe(false);
    });

    it('takes a second Next while the first page is loading as one page, not two requests', async () => {
      const run = bufferedRun();
      await run.finished;
      const before = calls.filter((call) => call.cmd === 'fetch_page').length;

      const first = run.nextPage();
      await run.nextPage();
      await first;

      expect(calls.filter((call) => call.cmd === 'fetch_page')).toHaveLength(before + 1);
      expect(run.pageIndex()).toBe(1);
    });

    it('goes to the last page, which is shorter, and stops there', async () => {
      const run = bufferedRun();
      await run.finished;

      await run.goToPage(2);
      const callsAfterGoTo = calls.length;
      await run.nextPage();

      expect(run.rows()).toEqual(rowsBetween(200, 250));
      expect([run.rangeStart(), run.rangeEnd()]).toEqual([201, 250]);
      expect(run.hasNext()).toBe(false);
      expect(calls).toHaveLength(callsAfterGoTo);
    });

    it('ignores a page index out of range', async () => {
      const run = bufferedRun();
      await run.finished;
      const before = calls.length;

      await run.goToPage(3);
      await run.goToPage(-1);
      await run.goToPage(1.5);

      expect(calls).toHaveLength(before);
      expect(run.pageIndex()).toBe(0);
    });

    it('changes the page size and shows the page that holds the current first row', async () => {
      const run = bufferedRun();
      await run.finished;
      await run.goToPage(1);

      await run.setPageSize(25);

      expect(calls.at(-1)?.args).toEqual({ resultId: 'result-1', offset: 100, pageSize: 25 });
      expect(run.rows()).toEqual(rowsBetween(100, 125));
      expect(run.pageSize()).toBe(25);
      expect(run.pageIndex()).toBe(4);
      expect(run.pageCount()).toBe(10);

      await run.setPageSize(250);

      expect(calls.at(-1)?.args).toEqual({ resultId: 'result-1', offset: 0, pageSize: 250 });
      expect(run.pageCount()).toBe(1);
      expect(run.rows()).toHaveLength(250);
    });

    it('clamps the page size to 1 to 500', async () => {
      const run = bufferedRun();
      await run.finished;

      await run.setPageSize(10_000);

      expect(calls.at(-1)?.args).toEqual({ resultId: 'result-1', offset: 0, pageSize: 500 });
    });

    it('reports a result cut at the buffer cap', async () => {
      const run = bufferedRun({ truncated: true });
      await run.finished;

      expect(run.truncated()).toBe(true);
    });

    it('shows how many rows are buffered while the rest arrives', async () => {
      let channel: Channel<QueryEvent> | undefined;
      respond((_cmd, args) => {
        channel = channelOf(args);
        return new Promise(() => undefined);
      });

      const run = ipc.runStatement('session-1', 'select * from big');
      channel?.onmessage({ kind: 'progress', bufferedRows: 1000 });

      expect(run.rowsBuffered()).toBe(1000);
      expect(run.status()).toBe('running');
      expect(run.hasNext()).toBe(false);
    });

    it('keeps the current page and reports the error when a page cannot be fetched', async () => {
      const run = bufferedRun();
      await run.finished;
      respond(() => Promise.reject({ kind: 'resultNotFound', resultId: 'result-1' }));

      await run.nextPage();

      expect(run.pageError()).toEqual({ kind: 'resultNotFound', resultId: 'result-1' });
      expect(run.rows()).toEqual(rowsBetween(0, 100));
      expect(run.loadingPage()).toBe(false);
    });

    it('releases the buffered result once when disposed', async () => {
      const run = bufferedRun();
      await run.finished;

      await run.dispose();
      await run.dispose();

      const releases = calls.filter((call) => call.cmd === 'release_result');
      expect(releases).toEqual([{ cmd: 'release_result', args: { resultId: 'result-1' } }]);
    });

    it('releases a result that arrives after the run was disposed', async () => {
      let resolveRun: (result: RunResult) => void = () => undefined;
      respond((cmd) =>
        cmd === 'run_statement' ? new Promise((resolve) => (resolveRun = resolve)) : null,
      );
      const run = ipc.runStatement('session-1', 'select 1');

      await run.dispose();
      resolveRun(runResult(0));
      await run.finished;
      await Promise.resolve();

      expect(calls.map((call) => call.cmd)).toEqual(['run_statement', 'release_result']);
    });
  });

  describe('sorting a buffered result', () => {
    const descending = [{ column: 'id', direction: 'desc' } as const];

    function sortableRun(sortAnswer: (sort: unknown) => unknown) {
      respond((cmd, args) => {
        if (cmd === 'run_statement') {
          const channel = channelOf(args);
          channel.onmessage({ kind: 'columns', columns });
          channel.onmessage({ kind: 'rows', rows: rowsBetween(0, 100) });
          return runResult(250);
        }
        if (cmd === 'sort_result') {
          return sortAnswer((args as { sort: unknown }).sort);
        }
        return { rows: rowsBetween(150, 250).reverse(), offset: 0, pageSize: 100, hasMore: true };
      });
      return ipc.runStatement('session-1', 'select * from big');
    }

    it('sorts in the backend and shows the first page in the new order', async () => {
      const run = sortableRun((sort) => sort);
      await run.finished;
      await run.nextPage();

      await run.sortBy([...descending]);

      expect(calls.find((call) => call.cmd === 'sort_result')!.args).toEqual({
        resultId: 'result-1',
        sort: descending,
      });
      expect(calls.at(-1)).toEqual({
        cmd: 'fetch_page',
        args: { resultId: 'result-1', offset: 0, pageSize: 100 },
      });
      expect(run.sort()).toEqual(descending);
      expect(run.pageIndex()).toBe(0);
      expect(run.rows()[0]).toEqual([{ type: 'int', value: 249 }]);
      expect(run.sorting()).toBe(false);
    });

    it('keeps the keys the backend applied', async () => {
      const run = sortableRun(() => []);
      await run.finished;

      await run.sortBy([{ column: 'gone', direction: 'asc' }]);

      expect(run.sort()).toEqual([]);
    });

    it('keeps the order and the page when the sort fails, and says why', async () => {
      const run = sortableRun(() => {
        throw { kind: 'resultNotFound', resultId: 'result-1' };
      });
      await run.finished;

      await run.sortBy([...descending]);

      expect(run.sort()).toEqual([]);
      expect(run.pageError()).toBeDefined();
      expect(run.rows()).toEqual(rowsBetween(0, 100));
      expect(run.sorting()).toBe(false);
    });

    it('cannot sort a table browse, which the database sorts', async () => {
      respond((cmd, args) => {
        channelOf(args).onmessage({ kind: 'columns', columns });
        return browseResult(0);
      });
      const run = ipc.browseTable('session-1', 'public', 'items');
      await run.finished;

      await run.sortBy([...descending]);

      expect(run.sortable()).toBe(false);
      expect(calls.some((call) => call.cmd === 'sort_result')).toBe(false);
    });
  });

  describe('browsing a table', () => {
    /** A table of 150 rows: pages come from `browse_table` with an OFFSET. */
    function browsedRun(): QueryRun {
      respond((_cmd, args) => {
        const { offset, pageSize, onEvent } = args as {
          offset: number;
          pageSize: number;
          onEvent: Channel<QueryEvent>;
        };
        const end = Math.min(150, offset + pageSize);
        onEvent.onmessage({ kind: 'rows', rows: rowsBetween(offset, end) });
        return browseResult(end - offset, { offset, pageSize, hasMore: end < 150 });
      });
      return ipc.browseTable('session-1', 'public', 'items');
    }

    it('asks for the first page of the table', async () => {
      const run = browsedRun();
      await run.finished;

      expect(calls[0].cmd).toBe('browse_table');
      expect(calls[0].args).toMatchObject({
        sessionId: 'session-1',
        schema: 'public',
        table: 'items',
        offset: 0,
        pageSize: 100,
      });
      expect(run.rows()).toEqual(rowsBetween(0, 100));
      expect(run.rowsBuffered()).toBeNull();
      expect(run.stableOrder()).toBe(true);
      expect(run.keyColumns()).toEqual(['id']);
      expect(run.editable()).toBe(true);
      expect(run.hasNext()).toBe(true);
    });

    it('does not know the page count until the last page', async () => {
      const run = browsedRun();
      await run.finished;
      expect(run.pageCount()).toBeNull();

      await run.nextPage();

      expect(calls.at(-1)?.args).toMatchObject({ offset: 100, pageSize: 100 });
      expect(run.rows()).toEqual(rowsBetween(100, 150));
      expect([run.rangeStart(), run.rangeEnd()]).toEqual([101, 150]);
      expect(run.hasNext()).toBe(false);
      expect(run.pageCount()).toBe(2);
    });

    it('goes back by querying the previous offset', async () => {
      const run = browsedRun();
      await run.finished;
      await run.nextPage();

      await run.previousPage();

      expect(calls.at(-1)?.args).toMatchObject({ offset: 0 });
      expect(run.rows()).toEqual(rowsBetween(0, 100));
    });

    describe('by key', () => {
      /** The same table, where each page reports the ids of its first and last rows as order keys. */
      function keyedRun(): QueryRun {
        respond((_cmd, args) => {
          const {
            offset: start,
            pageSize,
            onEvent,
          } = args as {
            offset: number;
            pageSize: number;
            onEvent: Channel<QueryEvent>;
          };
          const end = Math.min(150, start + pageSize);
          onEvent.onmessage({ kind: 'rows', rows: rowsBetween(start, end) });
          return browseResult(end - start, {
            offset: start,
            pageSize,
            hasMore: end < 150,
            firstKey: [{ type: 'int', value: start }],
            lastKey: [{ type: 'int', value: end - 1 }],
          });
        });
        return ipc.browseTable('session-1', 'public', 'items', { pageSize: 50 });
      }

      it('reads the next and previous pages from the keys of the page shown', async () => {
        const run = keyedRun();
        await run.finished;
        expect(calls[0].args).toMatchObject({ offset: 0, cursor: null });

        await run.nextPage();
        expect(calls.at(-1)?.args).toMatchObject({
          offset: 50,
          cursor: { kind: 'after', key: [{ type: 'int', value: 49 }] },
        });

        await run.previousPage();
        expect(calls.at(-1)?.args).toMatchObject({
          offset: 0,
          cursor: { kind: 'before', key: [{ type: 'int', value: 50 }] },
        });
        expect(run.rows()).toEqual(rowsBetween(0, 50));
      });

      it('jumps to another page and changes the page size by offset', async () => {
        const run = keyedRun();
        await run.finished;

        await run.goToPage(2);
        expect(calls.at(-1)?.args).toMatchObject({ offset: 100, cursor: null });

        await run.setPageSize(25);
        expect(calls.at(-1)?.args).toMatchObject({ offset: 100, pageSize: 25, cursor: null });
      });

      it('reads the last page from the end with an exact count, then goes back by key', async () => {
        const run = keyedRun();
        await run.finished;

        await run.goToPage(2, 120);
        expect(calls.at(-1)?.args).toMatchObject({
          offset: 100,
          cursor: { kind: 'last', rows: 20 },
        });

        await run.previousPage();
        expect(calls.at(-1)?.args).toMatchObject({
          offset: 50,
          cursor: { kind: 'before', key: [{ type: 'int', value: 100 }] },
        });
      });

      it('reads the last page by key at a full page when the count fills it', async () => {
        const run = keyedRun();
        await run.finished;

        await run.goToPage(2, 150);

        expect(calls.at(-1)?.args).toMatchObject({
          offset: 100,
          cursor: { kind: 'last', rows: 50 },
        });
      });

      it('reads a page that is not the last one by offset even with a count', async () => {
        const run = keyedRun();
        await run.finished;

        await run.goToPage(2, 400);
        await run.goToPage(0, 150);

        expect(calls.at(-2)?.args).toMatchObject({ offset: 100, cursor: null });
        expect(calls.at(-1)?.args).toMatchObject({ offset: 0, cursor: null });
      });

      it('shows the page where the backend says it starts', async () => {
        respond(() => browseResult(0, { offset: 100, pageSize: 50 }));
        const run = ipc.browseTable('session-1', 'public', 'items', { offset: 100, pageSize: 50 });
        await run.finished;
        respond(() => browseResult(0, { offset: 0, pageSize: 50, hasMore: true }));

        await run.previousPage();

        expect(calls.at(-1)?.args).toMatchObject({ offset: 50 });
        expect(run.pageOffset()).toBe(0);
      });
    });

    it('queries again with the new size when the page size changes', async () => {
      const run = browsedRun();
      await run.finished;
      await run.nextPage();

      await run.setPageSize(25);

      expect(calls.at(-1)?.args).toMatchObject({ offset: 100, pageSize: 25 });
      expect(run.rows()).toEqual(rowsBetween(100, 125));
      expect(run.pageSize()).toBe(25);
      expect(run.pageIndex()).toBe(4);
    });

    it('starts at the offset and page size it was given', async () => {
      respond(() => browseResult(0, { offset: 300, pageSize: 50 }));

      const run = ipc.browseTable('session-1', 'public', 'items', { offset: 300, pageSize: 50 });
      await run.finished;

      expect(calls[0].args).toMatchObject({ offset: 300, pageSize: 50 });
      expect(run.pageOffset()).toBe(300);
      expect(run.rangeStart()).toBe(0);
    });

    it('sends the whole table view by default and the given sort and filter otherwise', async () => {
      respond(() => browseResult(0));
      const view: TableView = {
        sort: [{ column: 'total', direction: 'desc' }],
        filter: 'total > 20',
      };

      await ipc.browseTable('session-1', 'public', 'items').finished;
      const run = ipc.browseTable('session-1', 'public', 'items', { view });
      await run.finished;
      await run.goToPage(0);

      expect(calls[0].args).toMatchObject({ view: { sort: [], filter: null } });
      expect(calls[1].args).toMatchObject({ view });
      // Every page of the run keeps the view.
      expect(calls.at(-1)?.args).toMatchObject({ view });
    });

    it('says when a table without a primary key can shift between pages', async () => {
      respond(() => browseResult(0, { stableOrder: false, keyColumns: [], editable: false }));

      const run = ipc.browseTable('session-1', 'public', 'log');
      await run.finished;

      expect(run.stableOrder()).toBe(false);
      expect(run.editable()).toBe(false);
    });

    it('has nothing to release when disposed', async () => {
      const run = browsedRun();
      await run.finished;
      const before = calls.length;

      await run.dispose();

      expect(calls).toHaveLength(before);
    });
  });

  it('reads the session time zone', async () => {
    respond(() => 'America/Argentina/Buenos_Aires');

    await expect(ipc.sessionTimeZone('session-1')).resolves.toBe('America/Argentina/Buenos_Aires');
    expect(calls[0]).toEqual({ cmd: 'session_time_zone', args: { sessionId: 'session-1' } });
  });

  it('loads the schema tree', async () => {
    const tree: SchemaTree = {
      schemas: [{ name: 'public', tables: [{ name: 'items', kind: 'table' }] }],
    };
    respond(() => tree);

    await expect(ipc.loadSchema('session-1')).resolves.toEqual(tree);
    expect(calls[0]).toEqual({ cmd: 'load_schema', args: { sessionId: 'session-1' } });
  });

  it('loads the columns of a table', async () => {
    respond(() => columns);

    await expect(ipc.loadColumns('session-1', 'public', 'items')).resolves.toEqual(columns);
    expect(calls[0]).toEqual({
      cmd: 'load_columns',
      args: { sessionId: 'session-1', schema: 'public', table: 'items' },
    });
  });

  it('turns a Tauri string rejection into a transport error', async () => {
    respond(() => Promise.reject('command load_schema not found'));

    await expect(ipc.loadSchema('session-1')).rejects.toEqual({
      kind: 'transport',
      message: 'command load_schema not found',
    });
  });
});
