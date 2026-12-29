import { NativeMenuItem } from '@core/ipc/app/native-menu-ipc.service';

/** What the cell menu needs to know about the grid and its selection. */
export type CellMenuState = {
  /** Whether the grid can edit; when not, the menu only copies. */
  editable: boolean;
  /** Whether the grid knows its table, so it can write the selection as `INSERT` statements. */
  canCopyAsInsert: boolean;
  /** Records the selection covers, for "Delete Row" or "Delete Rows". */
  selectedRows: number;
  /** Whether some selected cell can take NULL (not every column is NOT NULL). */
  canSetNull: boolean;
  /** Whether some selected row can go back to its column defaults (any row not marked for delete). */
  canSetDefault: boolean;
};

/** The grid commands the cell menu runs. */
export type CellMenuActions = {
  copy: () => void;
  copyWithHeaders: () => void;
  copyAsCsv: () => void;
  copyAsInsert: () => void;
  setNull: () => void;
  setDefault: () => void;
  deleteRows: () => void;
};

/** The native menu of a right-click on a cell: copy formats, and, in an editable grid, the edit commands. */
export function cellMenuItems(state: CellMenuState, actions: CellMenuActions): NativeMenuItem[] {
  const items: NativeMenuItem[] = [
    { kind: 'item', text: 'Copy', choose: actions.copy },
    { kind: 'item', text: 'Copy with Headers', choose: actions.copyWithHeaders },
    { kind: 'item', text: 'Copy as CSV', choose: actions.copyAsCsv },
    ...(state.canCopyAsInsert
      ? [{ kind: 'item' as const, text: 'Copy as INSERT', choose: actions.copyAsInsert }]
      : []),
  ];
  if (!state.editable) {
    return items;
  }
  return [
    ...items,
    { kind: 'separator' },
    { kind: 'item', text: 'Set to NULL', enabled: state.canSetNull, choose: actions.setNull },
    {
      kind: 'item',
      text: 'Set to Default',
      enabled: state.canSetDefault,
      choose: actions.setDefault,
    },
    { kind: 'separator' },
    {
      kind: 'item',
      text: state.selectedRows > 1 ? 'Delete Rows' : 'Delete Row',
      choose: actions.deleteRows,
    },
  ];
}
