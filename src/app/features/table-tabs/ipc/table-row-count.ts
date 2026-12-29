/** What `count_table_rows` returns (Rust `sessions::TableRowCount`). */
export type TableRowCount = {
  /** Rows matching the tab's filter; every row without one. */
  rows: number;
};
