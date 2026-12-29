import { Cell } from '@core/ipc/common/cell';
import { formatArray } from '@results/cells/format/format-array';

/**
 * The full text of a value, as it is copied and as the cell editor starts from: never shortened, bytes as
 * lowercase hex. `null` for SQL NULL, so callers decide how to spell it.
 */
export function cellToText(cell: Cell): string | null {
  switch (cell.type) {
    case 'null':
      return null;
    case 'bool':
      return cell.value ? 'true' : 'false';
    case 'int':
    case 'float':
      return String(cell.value);
    case 'array':
      return formatArray(cell.value);
    case 'other':
      return cell.value.text;
    default:
      return cell.value;
  }
}
