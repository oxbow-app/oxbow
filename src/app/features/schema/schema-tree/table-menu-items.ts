import { NativeMenuItem } from '@core/ipc/app/native-menu-ipc.service';

/** What a table or view row's menu can do. */
export type TableMenuActions = {
  open: () => void;
  openStructure: () => void;
  copyName: () => void;
  copyQualifiedName: () => void;
  refresh: () => void;
  /** Only tables take rows; views have no Import Data. */
  importData: (() => void) | null;
};

/**
 * The native menu of a right-click on a table or view in the schema tree. Import Data is off on a read-only
 * connection (`importEnabled` false).
 */
export function tableMenuItems(
  actions: TableMenuActions,
  refreshEnabled: boolean,
  importEnabled: boolean,
): NativeMenuItem[] {
  return [
    { kind: 'item', text: 'Open', choose: actions.open },
    { kind: 'item', text: 'Open Structure', choose: actions.openStructure },
    ...(actions.importData === null
      ? []
      : [
          {
            kind: 'item',
            text: 'Import Data…',
            enabled: importEnabled,
            choose: actions.importData,
          } as const,
        ]),
    { kind: 'item', text: 'Copy Name', choose: actions.copyName },
    { kind: 'item', text: 'Copy Qualified Name', choose: actions.copyQualifiedName },
    { kind: 'separator' },
    { kind: 'item', text: 'Refresh', enabled: refreshEnabled, choose: actions.refresh },
  ];
}

/** The native menu of a right-click on a schema row or a section header: only Refresh. */
export function refreshMenuItems(refresh: () => void, enabled: boolean): NativeMenuItem[] {
  return [{ kind: 'item', text: 'Refresh', enabled, choose: refresh }];
}
