/** Everything the sheet knows about where the rows go. */
export type ImportTargetDraft = {
  destination: ImportDestination;
  schema: string;
  /** The existing table picked. */
  table: string | null;
  mapping: ColumnMappingChoice;
  newTableName: string;
  newColumns: readonly NewColumnDraft[];
  /** The source column that is the new table's primary key; null for none. */
  primaryKey: string | null;
};

/** For each file column, the table column it goes into; null for one that is not imported. */
export type ColumnMappingChoice = ReadonlyMap<string, string | null>;

/** Whether the rows go into a table that exists or into one the import creates. */
export type ImportDestination = 'existing' | 'new';

/** A file column as a column of the new table, as the user is shaping it. */
export type NewColumnDraft = {
  source: string;
  name: string;
  dataType: string;
  /** Unchecked columns are left out of the table. */
  included: boolean;
};
