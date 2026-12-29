import { ReferentialAction } from '@structure/ipc/table-structure';

/** The Add Foreign Key form: one column of the table, the column it references, and the actions. */
export type ForeignKeyDraft = {
  column: string;
  referencedTable: string;
  referencedColumn: string;
  onDelete: ReferentialAction;
  onUpdate: ReferentialAction;
};
