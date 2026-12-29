import { EngineKind } from '@core/ipc/common/engine-kind';
import { FormatPlan, TextSelection } from '@editor/models/sql-editor-handle';
import { formatSql } from './format-sql';
import { mapCursorThroughFormat } from './map-cursor-through-format';

/**
 * Formats the selection, or the whole document when nothing is selected. A formatted selection stays
 * selected; with no selection the cursor stays next to the token it was on. Undefined when the text is
 * already formatted. Rejects like `formatSql`.
 */
export async function planFormat(
  engine: EngineKind,
  doc: string,
  selection: TextSelection,
): Promise<FormatPlan | undefined> {
  const from = Math.min(selection.anchor, selection.head);
  const to = Math.max(selection.anchor, selection.head);
  const hasSelection = to > from;
  const start = hasSelection ? from : 0;
  const end = hasSelection ? to : doc.length;
  const region = doc.slice(start, end);
  const formatted = await formatSql(engine, region);
  if (formatted === region) {
    return undefined;
  }
  if (hasSelection) {
    return {
      from: start,
      to: end,
      insert: formatted,
      anchor: start,
      head: start + formatted.length,
    };
  }
  const cursor = start + mapCursorThroughFormat(region, formatted, selection.head - start);
  return { from: start, to: end, insert: formatted, anchor: cursor, head: cursor };
}
