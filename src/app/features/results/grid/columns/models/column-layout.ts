/**
 * Which columns a grid hides and pins, by name, so the choice survives a new page, sort or filter (and a
 * query run again) that brings the same columns back. Kept per tab while it is open.
 */
export type ColumnLayout = {
  /** Names of the hidden columns. */
  hidden: readonly string[];
  /** Names of the pinned columns: each sticks to the left edge once scrolled to it, after the ones pinned before it. */
  pinned: readonly string[];
};

export const NO_COLUMN_LAYOUT: ColumnLayout = { hidden: [], pinned: [] };
