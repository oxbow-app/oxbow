/** A foreign key's id within a schema: its table and name (names are unique per table only). */
export function foreignKeyId(table: string, name: string): string {
  return `${table}\u0000${name}`;
}
