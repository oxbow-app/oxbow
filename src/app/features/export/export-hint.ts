import { ExportScope } from '@export/models/scope-option';
import { ExportOrigin, ExportTarget } from '@export/models/export-target';
import { FormatSpec } from '@export/models/format-spec';
import { MEMORY_LIMIT } from '@results/pages/memory-limit';

/** The one-line note under the options: what the chosen rows mean, or why Copy is off. Null when none. */
export function exportHint(
  target: ExportTarget,
  scope: ExportScope,
  spec: FormatSpec,
): string | null {
  if (scope === 'rerun') {
    return rerunHint(target.origin);
  }
  if (!spec.copyable) {
    return 'Excel files can be saved but not copied.';
  }
  if (scope !== 'all' || !target.run.truncated()) {
    return null;
  }
  if (target.run.atMemoryLimit()) {
    return `The result stopped at the memory limit (${MEMORY_LIMIT}). Choose Run Again to File to export every row.`;
  }
  return 'The result stopped at the row limit. Choose Run Again to File to export every row.';
}

const COPY_NOTE = 'Copy uses loaded rows only.';

/** What Run Again to File reads: the statement, or the table with the filter and sort the tab has set. */
function rerunHint(origin: ExportOrigin): string {
  if (origin.kind === 'query') {
    return `Runs the query again and writes every row to the file. ${COPY_NOTE}`;
  }
  const filtered = origin.view.filter !== null;
  const sorted = origin.view.sort.length > 0;
  if (filtered && sorted) {
    return `Reads the table again with this tab’s filter and sort, and writes every matching row to the file. ${COPY_NOTE}`;
  }
  if (filtered) {
    return `Reads the table again with this tab’s filter, and writes every matching row to the file. ${COPY_NOTE}`;
  }
  if (sorted) {
    return `Reads the table again with this tab’s sort, and writes every row to the file. ${COPY_NOTE}`;
  }
  return `Reads the whole table again and writes every row to the file. ${COPY_NOTE}`;
}
