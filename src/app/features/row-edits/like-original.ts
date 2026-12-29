import { Cell } from '@core/ipc/common/cell';

/**
 * `cell` with the type of the page's `original` when both hold text of different types (a proposed
 * `timestamp` for a column the driver reads as `timestampTz`), so the grid shows and compares it like its own
 * edits. Anything else is kept as it is.
 */
export function likeOriginal(original: Cell | undefined, cell: Cell): Cell {
  if (
    original === undefined ||
    original.type === cell.type ||
    !('value' in original) ||
    !('value' in cell) ||
    typeof original.value !== 'string' ||
    typeof cell.value !== 'string'
  ) {
    return cell;
  }
  return { ...original, value: cell.value } as Cell;
}
