/** What `applyEdits` reports once the transaction committed (Rust `commands::ApplyEditsResult`). */
export type ApplyEditsResult = {
  rowsAffected: number;
};
