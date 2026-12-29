/** The table grid edits apply to (Rust `edits::TableRef`). `schema` is `null` for an unqualified name. */
export type TableRef = {
  schema: string | null;
  table: string;
};
