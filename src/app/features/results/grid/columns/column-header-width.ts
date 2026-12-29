import { ColumnMeta } from '@core/ipc/common/column-meta';

/**
 * Rough width of the header font in CSS pixels per character, the cell's padding plus border, the key icon, and the
 * place the header keeps for the sort button (`--size-control`) even while it is hidden.
 */
const HEADER_CHAR = 7;
const CELL_CHROME = 18;
const KEY_ICON = 18;
const SORT_BUTTON = 26;

/** The width a column's label needs: key icon, name, type name and sort button. */
export function columnHeaderWidth(column: ColumnMeta): number {
  return (
    (column.name.length + column.typeName.length + 1) * HEADER_CHAR +
    CELL_CHROME +
    SORT_BUTTON +
    (column.isPrimaryKey ? KEY_ICON : 0)
  );
}
