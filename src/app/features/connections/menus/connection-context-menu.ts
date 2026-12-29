import { ConnectionGroup } from '@connections/ipc/connection-group';
import { NativeMenuItem } from '@core/ipc/app/native-menu-ipc.service';

/** What the context menu of a saved connection can do. */
export type ConnectionMenuActions = {
  connect: () => void;
  duplicate: () => void;
  moveTo: (groupId: string) => void;
  moveToNewGroup: () => void;
  removeFromGroup: () => void;
  moveUp: () => void;
  moveDown: () => void;
  delete: () => void;
};

/**
 * The native menu of a saved connection in the connection list: Connect, Duplicate, Move to Folder ▸ (every group,
 * the current one checked and doing nothing, then New Folder…), Remove from Folder when it is in one, Move Up and
 * Move Down (among its siblings, off at either end), and Delete….
 */
export function connectionContextMenu(
  groups: readonly ConnectionGroup[],
  state: { currentGroupId: string | null; canMoveUp: boolean; canMoveDown: boolean },
  actions: ConnectionMenuActions,
): NativeMenuItem[] {
  const targets: NativeMenuItem[] = groups.map((group) =>
    group.id === state.currentGroupId
      ? { kind: 'item', text: `✓ ${group.name}`, choose: () => undefined }
      : { kind: 'item', text: group.name, choose: () => actions.moveTo(group.id) },
  );
  return [
    { kind: 'item', text: 'Connect', choose: actions.connect },
    { kind: 'separator' },
    { kind: 'item', text: 'Duplicate', choose: actions.duplicate },
    {
      kind: 'submenu',
      text: 'Move to Folder',
      items: [
        ...targets,
        ...(targets.length > 0 ? [{ kind: 'separator' } as const] : []),
        { kind: 'item', text: 'New Folder…', choose: actions.moveToNewGroup },
      ],
    },
    ...(state.currentGroupId === null
      ? []
      : [{ kind: 'item', text: 'Remove from Folder', choose: actions.removeFromGroup } as const]),
    { kind: 'separator' },
    { kind: 'item', text: 'Move Up', enabled: state.canMoveUp, choose: actions.moveUp },
    { kind: 'item', text: 'Move Down', enabled: state.canMoveDown, choose: actions.moveDown },
    { kind: 'separator' },
    { kind: 'item', text: 'Delete…', choose: actions.delete },
  ];
}
