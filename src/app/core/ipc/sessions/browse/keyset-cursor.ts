import { Cell } from '@core/ipc/common/cell';

/**
 * Where a browse page starts when it is read by key instead of by OFFSET (Rust `KeysetCursor`): right after or
 * right before the row with this order key, as a `BrowseResult` gave it, or the last `rows` rows of the view
 * (the last page, as long as an exact count leaves it).
 */
export type KeysetCursor =
  { kind: 'after'; key: Cell[] } | { kind: 'before'; key: Cell[] } | { kind: 'last'; rows: number };
