import { GridValue } from '@shared/cells/grid-value';
import { csvField } from '@results/cells/delimited/csv-field';

/** Comma-separated text for the clipboard, one line per row; see `csvField` for how values are written. */
export function toCsv(rows: readonly (readonly GridValue[])[]): string {
  return rows.map((row) => row.map(csvField).join(',')).join('\n');
}
