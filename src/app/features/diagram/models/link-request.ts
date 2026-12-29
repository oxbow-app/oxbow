/** A foreign key asked for by dragging from a column to a column of another table, before its name and actions. */
export type LinkRequest = {
  table: string;
  column: string;
  referencedTable: string;
  referencedColumn: string;
};
