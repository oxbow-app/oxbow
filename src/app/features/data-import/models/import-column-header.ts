import { ChipOption } from '@data-import/column-chip/models/chip-option';

/** One column of the Import Data sheet's table, as its header shows it above the file's values. */
export type ImportColumnHeader = {
  /** A column of the new table (checkbox, name, type) or a file column mapped to an existing one. */
  kind: 'new' | 'existing';
  /** The file column. */
  source: string;
  included: boolean;
  /** New table: the column's name. */
  name: string;
  /** New table: its type; existing table: the table column it goes into, `''` for none. */
  value: string;
  options: readonly ChipOption[];
  /** The file holds numbers there, drawn in the number color. */
  number: boolean;
};
