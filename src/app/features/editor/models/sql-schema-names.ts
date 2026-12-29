/**
 * The names the editor autocompletes: schema -> the names of its tables and views. Columns are not here; the
 * editor asks for them per table (`SqlColumnLoader`). `defaultSchema` is the schema whose tables complete
 * without a prefix (`public` in PostgreSQL, the selected database in MySQL).
 */
export type SqlSchemaNames = {
  defaultSchema?: string;
  schemas: Readonly<Record<string, readonly string[]>>;
};
