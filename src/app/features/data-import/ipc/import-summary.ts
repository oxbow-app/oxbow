/** What a finished import reports (Rust `services::ImportSummary`). */
export type ImportSummary = {
  rowsImported: number;
  /** The import created the table. */
  createdTable: boolean;
};
