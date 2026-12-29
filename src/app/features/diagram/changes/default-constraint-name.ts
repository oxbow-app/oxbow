/**
 * The name the backend gives a foreign key (`fkey`), unique index (`key`) or index (`idx`) created without one:
 * `<table>_<columns>_<suffix>`. The backend also cuts it to the engine's longest identifier, so a pending
 * change should pass this name explicitly for the diagram and the database to agree.
 */
export function defaultConstraintName(
  table: string,
  columns: readonly string[],
  suffix: 'fkey' | 'key' | 'idx',
): string {
  return `${table}_${columns.join('_')}_${suffix}`;
}
