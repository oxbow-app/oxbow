import { NativeMenuItem } from '@core/ipc/app/native-menu-ipc.service';

/**
 * The native menu of a right-click on a schema row, or on a section header when the database has a single
 * schema (MySQL): Open Diagram, Import Data (into a new table of the schema) and Refresh. Import Data is off
 * (`importData` null) on a read-only connection.
 */
export function schemaMenuItems(
  openDiagram: () => void,
  importData: (() => void) | null,
  refresh: () => void,
  refreshEnabled: boolean,
): NativeMenuItem[] {
  return [
    { kind: 'item', text: 'Open Diagram', choose: openDiagram },
    {
      kind: 'item',
      text: 'Import Data…',
      enabled: importData !== null,
      choose: () => importData?.(),
    },
    { kind: 'separator' },
    { kind: 'item', text: 'Refresh', enabled: refreshEnabled, choose: refresh },
  ];
}
