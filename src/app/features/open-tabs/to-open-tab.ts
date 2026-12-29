import { OpenTab } from '@open-tabs/ipc/open-tabs';
import { WorkspaceTab } from '@tabs/models/workspace-tab';

/**
 * The form of `tab` that is remembered between runs; null for the Agent Activity, server, Search Data and definition tabs and an agent's SQL the user
 * has not edited, which are not.
 */
export function toOpenTab(tab: WorkspaceTab): OpenTab | null {
  switch (tab.kind) {
    case 'query':
      if (tab.file !== undefined) {
        return { kind: 'file', path: tab.file.path };
      }
      return tab.queryId === null ? null : { kind: 'query', queryId: tab.queryId };
    case 'table':
      return {
        kind: 'table',
        schema: tab.table.schema,
        table: tab.table.table,
        tableKind: tab.tableKind,
      };
    case 'diagram':
      return { kind: 'diagram', schema: tab.schema };
    case 'agent':
    case 'server':
    case 'search':
    case 'definition':
      return null;
  }
}
