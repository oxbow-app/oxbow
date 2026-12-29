import { countLabel } from './count-label';
import { isReadOnlyStatement } from './is-read-only-statement';
import { ExportTarget } from '@export/models/export-target';
import { ScopeOption } from '@export/models/scope-option';
import { CellRange } from '@results/grid/selection/models/cell-range';

/**
 * The Rows popup of the Export menu, with counts. "All Loaded Rows" exists only for editor results (a table
 * browse buffers nothing); "Run Again to File" only for a statement that reads, so a data change never runs
 * twice.
 */
export function scopeOptions(target: ExportTarget, selection: CellRange | null): ScopeOption[] {
  const { run, origin } = target;
  const buffered = run.rowsBuffered();
  const rerunnable = origin.kind === 'table' || isReadOnlyStatement(origin.sql);
  const selectionLabel =
    selection === null
      ? 'Selection'
      : `Selection (${countLabel(selection.bottom - selection.top + 1, 'row')} × ${countLabel(
          selection.right - selection.left + 1,
          'column',
        )})`;
  const options: ScopeOption[] = [
    {
      value: 'page',
      label: `Current Page (${countLabel(run.rows().length, 'row')})`,
      available: true,
    },
  ];
  if (origin.kind === 'query') {
    options.push({
      value: 'all',
      label:
        buffered === null ? 'All Loaded Rows' : `All Loaded Rows (${countLabel(buffered, 'row')})`,
      available: run.resultId() !== null,
    });
  }
  options.push(
    { value: 'selection', label: selectionLabel, available: selection !== null },
    {
      value: 'rerun',
      label: rerunnable ? 'Run Again to File (All Rows)' : 'Run Again to File (SELECT Only)',
      available: rerunnable,
    },
  );
  return options;
}
