import { ColumnMeta } from '@core/ipc/common/column-meta';
import { Row } from '@core/ipc/common/row';
import { QueryRun } from '@core/ipc/sessions/run/query-run';

/**
 * A real `QueryRun` that already succeeded with `rows` as its page: an editor result when `resultId` is set
 * (buffering `rowsBuffered` rows), a table browse when it is null.
 */
export async function finishedRun(options: {
  columns: ColumnMeta[];
  rows: Row[];
  resultId: string | null;
  offset?: number;
  rowsBuffered?: number;
  truncated?: boolean;
  atMemoryLimit?: boolean;
}): Promise<QueryRun> {
  const { columns, rows, resultId } = options;
  const run = new QueryRun(
    async (onEvent) => {
      onEvent({ kind: 'columns', columns });
      onEvent({ kind: 'rows', rows });
      return {
        summary: {
          rowsReturned: rows.length,
          rowsAffected: null,
          elapsedMs: 1,
          timeZone: null,
          stoppedEarly: false,
          messages: [],
        },
        pageSize: 100,
        offset: options.offset ?? 0,
        rowsBuffered: resultId === null ? null : (options.rowsBuffered ?? rows.length),
        truncated: options.truncated ?? false,
        atMemoryLimit: options.atMemoryLimit ?? false,
        fetchMore: null,
        hasMore: false,
        stableOrder: resultId === null ? true : null,
        keyColumns: [],
        editable: false,
        editTarget: null,
        columnSources: [],
        resultId,
        changesSchema: false,
        sorter: null,
        loader: {
          buffered: resultId !== null,
          load: (offset: number) => Promise.resolve({ rows, hasMore: false, offset }),
          release: () => Promise.resolve(),
        },
      };
    },
    () => Promise.resolve(),
  );
  await run.finished;
  return run;
}
