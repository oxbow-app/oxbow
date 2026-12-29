import { ColumnMeta } from '@core/ipc/common/column-meta';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { cellToText } from '@results/cells/format/cell-to-text';
import { EditBuffer } from '@row-edits/edit-buffer';
import { editorKindFor } from '@row-edits/editor-kind-for';
import { prettyJson } from '@row-edits/parse/pretty-json';
import { editTypeOf } from '@results/grid/editing/edit-type-of';
import { CellPosition } from '@results/grid/selection/models/cell-position';
import { EditSession } from '@row-edits/models/edit-session';

/**
 * What the cell editor popover opens with for a cell. `typed` replaces the value (the user started typing);
 * `null` starts from the current value. A cell that cannot change (read-only grid, a row marked for delete,
 * an array) opens read-only, and typing into it opens nothing (`null`).
 */
export function editSessionFor(
  buffer: EditBuffer,
  position: CellPosition,
  column: ColumnMeta,
  typed: string | null,
  editable: boolean,
  engine: EngineKind | null = null,
): EditSession | null {
  const type = editTypeOf(buffer, position, column, engine);
  const readOnly = !editable || buffer.deleted().has(position.row) || editorKindFor(type) === null;
  if (readOnly && typed !== null) {
    return null;
  }
  const value = buffer.valueAt(position.row, position.col);
  const raw = value === undefined ? null : cellToText(value);
  const current = raw !== null && type === 'json' ? prettyJson(raw) : raw;
  return {
    ...position,
    type,
    value,
    text: typed !== null && type !== 'bool' ? typed : current,
    copyText: raw ?? (value === undefined ? 'DEFAULT' : 'NULL'),
    typed: typed !== null,
    nullable: column.nullable,
    name: column.name,
    typeName: column.typeName,
    readOnly,
    canSetDefault: buffer.canSetDefault(position.row),
  };
}
