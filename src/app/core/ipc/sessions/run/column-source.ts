/** The table column a result column reads (Rust `domain::ColumnSource`). A column read through a view names the view. */
export type ColumnSource = {
  /** The schema, or the database in engines where that is the namespace (MySQL). */
  schema: string;
  table: string;
  column: string;
};
