/**
 * The schema sent to check a script (Rust `sql::Catalog`): every schema with its tables and views, and the
 * columns of the tables loaded so far. A table sent with no columns is one whose columns could not be read.
 */
export type SqlCatalog = {
  schemas: Readonly<Record<string, readonly string[]>>;
  columns: readonly SqlTableColumns[];
};

/** The column names of one table or view (Rust `sql::TableColumns`). */
export type SqlTableColumns = {
  schema: string;
  table: string;
  columns: readonly string[];
};
