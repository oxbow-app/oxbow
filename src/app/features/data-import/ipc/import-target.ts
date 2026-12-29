/**
 * Where an import's rows go (Rust `import::ImportTarget`). `schema` is the database in MySQL. A file column
 * that is not listed is not imported.
 */
export type ImportTarget =
  | { kind: 'existingTable'; schema: string; table: string; columns: ColumnMapping[] }
  | {
      kind: 'newTable';
      schema: string;
      table: string;
      columns: NewTableColumn[];
      /** Column names (new ones), in key order; empty for a table without a primary key. */
      primaryKey: string[];
    };

/** A file column and the table column it goes into (Rust `import::ColumnMapping`). */
export type ColumnMapping = {
  source: string;
  target: string;
};

/** A file column and the column it becomes in a new table (Rust `import::NewTableColumn`). */
export type NewTableColumn = {
  source: string;
  name: string;
  /** SQL, as typed or accepted from the preview (`bigint`, `decimal(6,2)`). */
  dataType: string;
};
