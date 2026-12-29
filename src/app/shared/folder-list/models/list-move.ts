/** Where an item was dragged or moved: a group (`groupId`) or the top level (`null`), at `index` in it. */
export type ItemPlacement = { id: string; groupId: string | null; index: number };

/** A group dragged or moved to index `to` of the top level. */
export type GroupPlacement = { id: string; to: number };

/** A move in a list with groups: put an item somewhere, or move a group. */
export type ListMove =
  { kind: 'item'; placement: ItemPlacement } | { kind: 'group'; placement: GroupPlacement };
