/** Statements that only read: running them again for an export changes nothing. */
const READ_ONLY = new Set([
  'SELECT',
  'WITH',
  'TABLE',
  'VALUES',
  'SHOW',
  'EXPLAIN',
  'DESCRIBE',
  'DESC',
]);

/** Leading whitespace, `-- line` and `/* block *\/` comments. */
const LEADING_NOISE = /^(?:\s+|--[^\n]*(?:\n|$)|\/\*[\s\S]*?\*\/)*/;

/**
 * Whether `sql` may run again for "Run Again to File": it must start with a reading keyword, so an UPDATE or
 * INSERT ... RETURNING never runs twice. `WITH` is allowed although a PostgreSQL CTE can hold a data change;
 * the menu says the query runs again.
 */
export function isReadOnlyStatement(sql: string): boolean {
  const start = sql.replace(LEADING_NOISE, '');
  const keyword = /^[A-Za-z]+/.exec(start)?.[0].toUpperCase() ?? '';
  return READ_ONLY.has(keyword);
}
