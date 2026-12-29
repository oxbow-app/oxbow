import { ColumnMeta } from '@core/ipc/common/column-meta';
import { QuerySummary } from '@core/ipc/sessions/run/query-summary';
import { formatRows } from '@results/format/format-rows';

/**
 * What a finished statement produced: "42 rows" for one that returns rows, "3 rows affected" for one that
 * changes data, "Done" for one that reports neither (DDL, `SET`).
 */
export function outcomeLabel(columns: readonly ColumnMeta[], summary: QuerySummary): string {
  if (columns.length > 0) {
    return formatRows(summary.rowsReturned);
  }
  if (summary.rowsAffected !== null) {
    return formatRows(summary.rowsAffected, true);
  }
  return 'Done';
}
