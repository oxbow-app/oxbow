import { SchemaChange } from '@diagram/ipc/schema-change';

/**
 * Dropping a table or column that foreign keys use: the question to ask, and the changes that drop the keys
 * first and then the table or column.
 */
export type DropRequest = {
  heading: string;
  message: string;
  confirmLabel: string;
  changes: SchemaChange[];
};
