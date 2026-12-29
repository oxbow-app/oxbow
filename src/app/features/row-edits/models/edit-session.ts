import { CellType } from '@shared/cells/cell-type';
import { GridValue } from '@shared/cells/grid-value';

/** The cell open in the cell editor popover, and what the popover starts with. */
export type EditSession = {
  row: number;
  col: number;
  /** The type the new value is read as. */
  type: CellType;
  /** The cell's value now (its edit, if any); `undefined` for an inserted row's column default. */
  value: GridValue;
  /** The text the field starts with (JSON indented); `null` when the cell is NULL or the default. */
  text: string | null;
  /** What Copy Value copies: the raw value as text, `NULL` for NULL. */
  copyText: string;
  /** Opened by typing into the cell: `text` is what was typed, and the caret goes to its end. */
  typed: boolean;
  /** Whether the column accepts NULL; `null` when the engine did not say. */
  nullable: boolean | null;
  name: string;
  typeName: string;
  /** Shown with Copy only: the grid is read-only, the row is marked for delete or the type can't be edited. */
  readOnly: boolean;
  /** An inserted row, whose cells can go back to the column default. */
  canSetDefault: boolean;
};
