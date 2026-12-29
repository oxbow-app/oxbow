import { NativeMenuItem } from '@core/ipc/app/native-menu-ipc.service';

/** What a function, procedure, sequence, type or event row's menu can do. */
export type ObjectMenuActions = {
  openDefinition: () => void;
  copyName: () => void;
  refresh: () => void;
};

/** The native menu of a right-click on an object in the Objects section. */
export function objectMenuItems(
  actions: ObjectMenuActions,
  refreshEnabled: boolean,
): NativeMenuItem[] {
  return [
    { kind: 'item', text: 'Open Definition', choose: actions.openDefinition },
    { kind: 'item', text: 'Copy Name', choose: actions.copyName },
    { kind: 'separator' },
    { kind: 'item', text: 'Refresh', enabled: refreshEnabled, choose: actions.refresh },
  ];
}
