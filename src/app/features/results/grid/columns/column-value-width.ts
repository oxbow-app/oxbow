import { ColumnMeta } from '@core/ipc/common/column-meta';
import { cellTypeForTypeName } from '@results/cells/cell-type-for-type-name';
import { CellType } from '@shared/cells/cell-type';

/** Rough width of a mono font's character as a share of its size, and the cell's side padding plus border. */
const MONO_CHAR_EM = 0.6;
const CELL_CHROME = 18;
const DEFAULT_CHARS = 22;

/** Characters a typical value of each type needs. */
const VALUE_CHARS: Partial<Record<CellType, number>> = {
  int: 8,
  float: 10,
  decimal: 10,
  bool: 5,
  uuid: 36,
  date: 10,
  time: 15,
  timestamp: 26,
  timestampTz: 29,
  json: 30,
  bytes: 24,
};

/** The width a typical value of a column needs, from its type name, with values `fontSize` pixels high. */
export function columnValueWidth(column: ColumnMeta, fontSize: number): number {
  const chars = VALUE_CHARS[cellTypeForTypeName(column.typeName)] ?? DEFAULT_CHARS;
  return chars * fontSize * MONO_CHAR_EM + CELL_CHROME;
}
