/** How many pages `totalRows` rows fill at `pageSize` rows each; an empty result still has its one page. */
export function pageCountFor(totalRows: number, pageSize: number): number {
  if (pageSize < 1) {
    return 1;
  }
  return Math.max(1, Math.ceil(totalRows / pageSize));
}
