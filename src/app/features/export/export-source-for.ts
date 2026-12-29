import { ExportSource } from '@export/ipc/export-source';
import { clampedSelection } from './clamped-selection';
import { ExportScope } from '@export/models/scope-option';
import { ExportTarget } from '@export/models/export-target';
import { CellRange } from '@results/grid/selection/models/cell-range';

/** `count` consecutive numbers from `start`. */
function span(start: number, count: number): number[] {
  return Array.from({ length: count }, (_, index) => start + index);
}

/**
 * What the backend exports for `scope`, or null when the scope does not apply (no session, no buffered
 * result, an empty selection).
 *
 * Editor results are read from the backend's buffer by index; a table page and its selections are sent as
 * the rows the grid shows, since a browse buffers nothing. Pending grid edits are not exported: the rows are
 * the ones the server returned.
 */
export function exportSourceFor(
  target: ExportTarget,
  scope: ExportScope,
  selection: CellRange | null,
): ExportSource | null {
  const { run, sessionId, origin } = target;
  if (sessionId === null) {
    return null;
  }
  const resultId = run.resultId();
  const rows = run.rows();
  const columns = run.columns();
  switch (scope) {
    case 'rerun':
      return origin.kind === 'query'
        ? { kind: 'query', sessionId, sql: origin.sql }
        : {
            kind: 'table',
            sessionId,
            schema: origin.table.schema ?? '',
            table: origin.table.table,
            view: origin.view,
          };
    case 'all':
      return resultId === null
        ? null
        : { kind: 'result', resultId, scope: { kind: 'all' }, columns: null };
    case 'page':
      if (resultId === null) {
        return { kind: 'rows', sessionId, columns, rows };
      }
      return {
        kind: 'result',
        resultId,
        scope: { kind: 'page', offset: run.pageOffset(), size: rows.length },
        columns: null,
      };
    case 'selection': {
      const range = clampedSelection(selection, rows.length);
      if (range === null) {
        return null;
      }
      const rowCount = range.bottom - range.top + 1;
      const colCount = range.right - range.left + 1;
      if (resultId === null) {
        return {
          kind: 'rows',
          sessionId,
          columns: columns.slice(range.left, range.right + 1),
          rows: rows
            .slice(range.top, range.bottom + 1)
            .map((row) => row.slice(range.left, range.right + 1)),
        };
      }
      return {
        kind: 'result',
        resultId,
        scope: { kind: 'rows', indices: span(run.pageOffset() + range.top, rowCount) },
        columns: span(range.left, colCount),
      };
    }
  }
}
