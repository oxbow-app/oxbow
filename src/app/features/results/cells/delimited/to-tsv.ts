import { GridValue } from '@shared/cells/grid-value';
import { tsvField } from '@results/cells/delimited/tsv-field';

/**
 * Tab-separated text for the clipboard, one line per row. NULL is written `NULL` so it stays distinct from an
 * empty string; an unset value of an inserted row is written `DEFAULT`. A field with a tab, a newline or a
 * double quote is quoted the way spreadsheets read it back.
 */
export function toTsv(rows: readonly (readonly GridValue[])[]): string {
  return rows.map((row) => row.map(tsvField).join('\t')).join('\n');
}
