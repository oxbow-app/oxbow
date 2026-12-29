/**
 * The table an editor result can be edited in (Rust `sessions::EditTarget`): a plain read whose columns all
 * come from it, with its primary key among them.
 */
export type EditTarget = {
  schema: string;
  table: string;
  /** The table column behind each result column, in result order. */
  columns: string[];
  /** The result columns that hold the primary key; grid edits find a row by them. */
  keyColumns: string[];
};
