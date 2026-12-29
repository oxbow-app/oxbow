import { TableRef } from '@core/ipc/common/table-ref';

/** The id of the tab that browses `table`, so opening the same table twice focuses its tab. */
export function tableTabId(table: TableRef): string {
  return `table:${table.schema ?? ''}.${table.table}`;
}
