import { ColumnMeta } from '@core/ipc/common/column-meta';
import { ResultScope } from '@export/ipc/result-scope';
import { Row } from '@core/ipc/common/row';
import { TableView } from '@core/ipc/sessions/browse/table-view';

/**
 * What to export (Rust `services::ExportSource`).
 *
 * - `result`: rows of a buffered editor result, from Rust memory; `columns` picks columns by index (null: all).
 * - `rows`: rows the frontend holds (a table page or a selection of it); the session sets the SQL dialect.
 * - `query` and `table`: run again and stream every row, with no cap. Files only, never the clipboard. A
 *   table exports with its tab's filter and sort.
 */
export type ExportSource =
  | { kind: 'result'; resultId: string; scope: ResultScope; columns: number[] | null }
  | { kind: 'rows'; sessionId: string; columns: ColumnMeta[]; rows: Row[] }
  | { kind: 'query'; sessionId: string; sql: string }
  | { kind: 'table'; sessionId: string; schema: string; table: string; view: TableView };
