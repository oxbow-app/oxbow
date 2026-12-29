import { EditorKind } from '@row-edits/models/editor-kind';
import { CellType } from '@shared/cells/cell-type';

/** The input that edits a value of this type, or `null` when the grid cannot edit it inline (arrays). */
export function editorKindFor(type: CellType): EditorKind | null {
  switch (type) {
    case 'array':
      return null;
    case 'bool':
      return 'bool';
    case 'date':
      return 'date';
    case 'int':
      return 'integer';
    case 'float':
    case 'decimal':
      return 'decimal';
    default:
      return 'text';
  }
}
