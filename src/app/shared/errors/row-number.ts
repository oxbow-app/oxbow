/** A file row number as people read it: `1,234`. */
export function rowNumber(row: number): string {
  return row.toLocaleString('en-US');
}
