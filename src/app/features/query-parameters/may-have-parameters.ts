/**
 * Whether `sql` could hold a query parameter at all: it has a `:` or a `?`. A cheap first look, so a
 * statement without either runs without asking the backend; the backend decides what really is one.
 */
export function mayHaveParameters(sql: string): boolean {
  return sql.includes(':') || sql.includes('?');
}
