import { NativeMenuItem } from '@core/ipc/app/native-menu-ipc.service';

/** What the context menu of a group in the connection list can do. */
export type GroupMenuActions = {
  rename: () => void;
  moveUp: () => void;
  moveDown: () => void;
  delete: () => void;
};

/**
 * The native menu of a group's header: Rename…, Move Up and Move Down (among the top-level items, off at either
 * end), and Delete Folder, with an ellipsis when it asks first because the group holds connections.
 */
export function groupContextMenu(
  state: { canMoveUp: boolean; canMoveDown: boolean; empty: boolean },
  actions: GroupMenuActions,
): NativeMenuItem[] {
  return [
    { kind: 'item', text: 'Rename…', choose: actions.rename },
    { kind: 'separator' },
    { kind: 'item', text: 'Move Up', enabled: state.canMoveUp, choose: actions.moveUp },
    {
      kind: 'item',
      text: 'Move Down',
      enabled: state.canMoveDown,
      choose: actions.moveDown,
    },
    { kind: 'separator' },
    {
      kind: 'item',
      text: state.empty ? 'Delete Folder' : 'Delete Folder…',
      choose: actions.delete,
    },
  ];
}
