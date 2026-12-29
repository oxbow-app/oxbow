/** One table in the hidden-objects picker. */
export type McpHiddenTableRow = {
  /** `schema.table`, unique in the list. */
  readonly key: string;
  readonly schema: string;
  readonly table: string;
  /** Hidden whole, with all its columns. */
  readonly hidden: boolean;
  /** How many of its columns are hidden on their own. */
  readonly hiddenColumns: number;
};
