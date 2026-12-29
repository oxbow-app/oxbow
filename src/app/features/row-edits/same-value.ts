import { Cell } from '@core/ipc/common/cell';
import { cellsEqual } from '@shared/cells/cells-equal';

/**
 * Whether a value from outside the grid (an agent's proposal) names the same value as a cell of the page, even
 * when the two carry different text types: MySQL reads a `TIMESTAMP` as `timestampTz` while the proposal, built
 * from the declared type, says `timestamp`.
 */
export function sameValue(original: Cell | undefined, other: Cell): boolean {
  if (original === undefined) {
    return false;
  }
  if (cellsEqual(original, other)) {
    return true;
  }
  return (
    'value' in original &&
    'value' in other &&
    typeof original.value !== 'object' &&
    typeof other.value !== 'object' &&
    String(original.value) === String(other.value)
  );
}
