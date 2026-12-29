import { ColumnValue } from '@row-edits/ipc/pending-change';
import { GridValue } from '@shared/cells/grid-value';
import { ReferenceLink, RowsRequest } from '@results/grid/references/models/row-references';

/** The rows `link` leads to from a row with these values; null while a key value is NULL or unset. */
export function linkRequest(link: ReferenceLink, values: readonly GridValue[]): RowsRequest | null {
  const key: ColumnValue[] = [];
  for (const { col, column } of link.key) {
    const value = values[col];
    if (value === undefined || value.type === 'null') {
      return null;
    }
    key.push([column, value]);
  }
  return { table: link.table, key };
}
