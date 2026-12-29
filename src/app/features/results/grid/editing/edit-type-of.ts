import { ColumnMeta } from '@core/ipc/common/column-meta';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { cellTypeForTypeName } from '@results/cells/cell-type-for-type-name';
import { CellType } from '@shared/cells/cell-type';
import { EditBuffer } from '@row-edits/edit-buffer';
import { CellPosition } from '@results/grid/selection/models/cell-position';

/** The type an edited value takes: its current or original value's, else the one the column's type name says. */
export function editTypeOf(
  buffer: EditBuffer,
  position: CellPosition,
  column: ColumnMeta,
  engine: EngineKind | null = null,
): CellType {
  const value = buffer.valueAt(position.row, position.col);
  if (value !== undefined && value.type !== 'null') {
    return value.type;
  }
  const original = buffer.originalAt(position.row, position.col);
  if (original !== undefined && original.type !== 'null') {
    return original.type;
  }
  return cellTypeForTypeName(column.typeName, engine);
}
