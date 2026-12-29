import { Service } from '@angular/core';
import { Channel } from '@tauri-apps/api/core';
import { invokeCommand } from '@core/ipc/invoke-command';
import { BrowsePageLoader } from '@core/ipc/sessions/browse/browse-page-loader';
import { BufferedPageLoader } from '@core/ipc/sessions/browse/buffered-page-loader';
import { Cell } from '@core/ipc/common/cell';
import { DatabaseInfo } from '@core/ipc/sessions/database-info';
import { DEFAULT_PAGE_SIZE } from '@core/ipc/sessions/browse/default-page-size';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { QueryEvent } from '@core/ipc/sessions/run/query-run-start';
import { RunResult } from '@core/ipc/sessions/run/run-result';
import { SchemaTree } from '@core/ipc/sessions/schema/schema-tree';
import { TableView } from '@core/ipc/sessions/browse/table-view';
import { EMPTY_TABLE_VIEW } from '@core/ipc/sessions/browse/empty-table-view';
import { QueryRun } from '@core/ipc/sessions/run/query-run';
import { toSummary } from '@core/ipc/sessions/run/to-summary';
import { FetchMoreResult } from '@core/ipc/sessions/run/fetch-more-result';
import { MoreFetcher } from '@core/ipc/sessions/run/more-fetcher';
import { SortKey } from '@core/ipc/common/sort-key';

/** Open database sessions. Every promise rejects with an `IpcError`. */
@Service()
export class SessionsIpcService {
  /** Connects with the saved connection and resolves with the new session's id. */
  open(connectionId: string): Promise<string> {
    return invokeCommand('open_session', { connectionId });
  }

  /** Closes the session, cancelling a statement still running on it. */
  close(sessionId: string): Promise<void> {
    return invokeCommand('close_session', { sessionId });
  }

  /** The databases of the server the session is connected to, the current one flagged. */
  listDatabases(sessionId: string): Promise<DatabaseInfo[]> {
    return invokeCommand('list_databases', { sessionId });
  }

  /**
   * Opens a session on another database of the same saved connection, closes `sessionId` (freeing its
   * results) and resolves with the new session's id.
   */
  switchDatabase(sessionId: string, database: string): Promise<string> {
    return invokeCommand('switch_database', { sessionId, database });
  }

  /**
   * Runs one statement once. The returned run holds one page of rows: the first page streams in while the
   * statement runs, the rest (up to the backend's buffer cap) is paged from memory with `nextPage()` and
   * friends, and `dispose()` frees it. `params` bind to the placeholders in order (`$1` in PostgreSQL, `?`
   * in MySQL). `pageSize` (1 to 500, default 100) sets the first page. Statements on one session run one at
   * a time; a second run waits for the first.
   */
  runStatement(
    sessionId: string,
    sql: string,
    params: Cell[] = [],
    pageSize?: number,
    parameters?: Readonly<Record<string, Cell>>,
    allowImplicitCommit = false,
  ): QueryRun {
    const channel = new Channel<QueryEvent>();
    return new QueryRun(
      async (onEvent) => {
        channel.onmessage = onEvent;
        const result = await invokeCommand<RunResult>('run_statement', {
          sessionId,
          sql,
          params,
          ...(pageSize === undefined ? {} : { pageSize }),
          ...(parameters === undefined ? {} : { parameters }),
          ...(allowImplicitCommit ? { allowImplicitCommit } : {}),
          onEvent: channel,
        });
        return {
          summary: toSummary(result),
          pageSize: result.pageSize,
          offset: 0,
          rowsBuffered: result.rowsBuffered,
          truncated: result.truncated,
          atMemoryLimit: result.atMemoryLimit,
          fetchMore: result.canFetchMore ? this.moreFetcher(result.resultId) : null,
          sorter: (sort) =>
            invokeCommand<SortKey[]>('sort_result', { resultId: result.resultId, sort }),
          hasMore: result.rowsBuffered > result.pageSize,
          stableOrder: null,
          keyColumns: result.editTarget?.keyColumns ?? [],
          editable: result.editTarget !== null,
          editTarget: result.editTarget,
          columnSources: result.columnSources,
          resultId: result.resultId,
          changesSchema: result.changesSchema,
          loader: new BufferedPageLoader(result.resultId),
        };
      },
      () => this.cancel(sessionId),
    );
  }

  /**
   * Browses a table, `SELECT * ... WHERE (<filter>) ORDER BY <sort keys>, <primary key>`, one page per query.
   * Same page navigation as `runStatement`; `pageCount` stays null until the last page. `stableOrder` is
   * false for a table with no primary key, whose pages may shift between requests. A filter the backend
   * rejects (a `;`, an unclosed string or comment) or the server cannot run fails the run with a `driver`
   * error of kind `query`.
   */
  browseTable(
    sessionId: string,
    schema: string,
    table: string,
    options: { offset?: number; pageSize?: number; view?: TableView } = {},
  ): QueryRun {
    const channel = new Channel<QueryEvent>();
    const loader = new BrowsePageLoader(sessionId, schema, table, options.view ?? EMPTY_TABLE_VIEW);
    return new QueryRun(
      async (onEvent) => {
        channel.onmessage = onEvent;
        const result = await loader.run(
          channel,
          options.offset ?? 0,
          options.pageSize ?? DEFAULT_PAGE_SIZE,
        );
        return {
          summary: toSummary(result),
          pageSize: result.pageSize,
          offset: result.offset,
          rowsBuffered: null,
          truncated: false,
          atMemoryLimit: false,
          fetchMore: null,
          sorter: null,
          hasMore: result.hasMore,
          stableOrder: result.stableOrder,
          keyColumns: result.keyColumns,
          editable: result.editable,
          editTarget: null,
          columnSources: [],
          resultId: null,
          changesSchema: false,
          loader,
        };
      },
      () => this.cancel(sessionId),
    );
  }

  /** Reads on from the buffered result `resultId`, whose statement paused at the cap (`fetch_more`). */
  private moreFetcher(resultId: string): MoreFetcher {
    return (rows, onProgress) => {
      const channel = new Channel<QueryEvent>();
      channel.onmessage = (event) => {
        if (event.kind === 'progress') {
          onProgress(event.bufferedRows);
        }
      };
      return invokeCommand<FetchMoreResult>('fetch_more', { resultId, rows, onEvent: channel });
    };
  }

  /** Asks the server to stop the statement running on the session; a no-op when none is. */
  cancel(sessionId: string): Promise<void> {
    return invokeCommand('cancel_statement', { sessionId });
  }

  /** The zone the session shows zoned timestamps in, known before any statement runs; null when it has none. */
  sessionTimeZone(sessionId: string): Promise<string | null> {
    return invokeCommand('session_time_zone', { sessionId });
  }

  loadSchema(sessionId: string): Promise<SchemaTree> {
    return invokeCommand('load_schema', { sessionId });
  }

  loadColumns(sessionId: string, schema: string, table: string): Promise<ColumnMeta[]> {
    return invokeCommand('load_columns', { sessionId, schema, table });
  }
}
