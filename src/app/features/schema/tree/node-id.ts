const SEPARATOR = '\u001f';

/** Stable ids for tree rows; the schema, group and table names can contain any character but the separator. */
export const nodeId = {
  schema: (schema: string): string => `schema${SEPARATOR}${schema}`,
  /** A schema's row inside the Tables or the Views section. */
  group: (schema: string, group: 'tables' | 'views'): string =>
    `group${SEPARATOR}${schema}${SEPARATOR}${group}`,
  table: (schema: string, table: string): string =>
    `table${SEPARATOR}${schema}${SEPARATOR}${table}`,
  column: (schema: string, table: string, column: string): string =>
    `column${SEPARATOR}${schema}${SEPARATOR}${table}${SEPARATOR}${column}`,
  status: (schema: string, table: string): string =>
    `status${SEPARATOR}${schema}${SEPARATOR}${table}`,
  /** A schema's row in the Objects section (several schemas). */
  objectsSchema: (schema: string): string => `objects${SEPARATOR}${schema}`,
  objectGroup: (schema: string, group: string): string =>
    `objectGroup${SEPARATOR}${schema}${SEPARATOR}${group}`,
  /** `signature` tells PostgreSQL overloads apart; empty for everything else. */
  object: (schema: string, kind: string, name: string, signature = ''): string =>
    `object${SEPARATOR}${schema}${SEPARATOR}${kind}${SEPARATOR}${name}${SEPARATOR}${signature}`,
  objectsStatus: (schema: string): string => `objectsStatus${SEPARATOR}${schema}`,
} as const;
