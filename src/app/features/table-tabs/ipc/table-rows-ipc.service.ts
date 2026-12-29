import { Service } from '@angular/core';
import { invokeCommand } from '@core/ipc/invoke-command';
import { TableView } from '@core/ipc/sessions/browse/table-view';
import { TableRowCount } from '@table-tabs/ipc/table-row-count';
import { ColumnValue } from '@row-edits/ipc/pending-change';
import { KeyRow } from '@core/ipc/common/key-row';
import { TableRef } from '@core/ipc/common/table-ref';

/**
 * How many rows a table tab's view holds, the filter that picks a row by its key, and that row itself. Every
 * promise rejects with an `IpcError`.
 */
@Service()
export class TableRowsIpcService {
  /**
   * Counts the rows `view`'s filter matches (`SELECT COUNT(*)`), on a connection of its own so pages keep
   * loading meanwhile, under the connection's query timeout. `countId` is what `cancelRowCount` stops it by;
   * a cancelled count rejects with a `cancelled` error.
   */
  countRows(
    sessionId: string,
    countId: string,
    schema: string,
    table: string,
    view: TableView,
  ): Promise<TableRowCount> {
    return invokeCommand('count_table_rows', { sessionId, countId, schema, table, view });
  }

  /** Stops the count `countId` on the server; a no-op once it ended. */
  cancelRowCount(countId: string): Promise<void> {
    return invokeCommand('cancel_row_count', { countId });
  }

  /**
   * A filter selecting the rows with this key (`"a" = 1 AND "b" = 'x'`), written by the backend in the
   * session's SQL dialect; null for an empty key. Nothing runs on the server.
   */
  rowKeyFilter(sessionId: string, key: ColumnValue[]): Promise<string | null> {
    return invokeCommand('row_key_filter', { sessionId, key });
  }

  /**
   * The row of `table` whose key columns hold these values, with the table's columns, read on the session like
   * a page of its tab (so it sees the open transaction's changes).
   */
  loadKeyRow(sessionId: string, table: TableRef, key: ColumnValue[]): Promise<KeyRow> {
    return invokeCommand('load_key_row', { sessionId, table, key });
  }
}
