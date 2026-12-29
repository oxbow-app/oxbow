import { Service, inject, linkedSignal } from '@angular/core';
import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';
import { TableTab, WorkspaceTab } from '@tabs/models/workspace-tab';
import { TabsService } from '@tabs/tabs.service';
import { SessionStateService } from '@session/session-state.service';
import { FilterHistoryService } from '@table-tabs/filter-history/filter-history.service';
import { TableRowsIpcService } from '@table-tabs/ipc/table-rows-ipc.service';
import { RowEditsIpcService } from '@row-edits/ipc/row-edits-ipc.service';
import { WorkspacePreferencesService } from '@shared/preferences/workspace-preferences.service';
import { TableSession } from './table-session';

type Entry = { tab: TableTab; session: TableSession };

/**
 * One `TableSession` per open table tab, keyed by the tab object (see `QuerySessions`). The tab's component
 * opens the session when it first renders and disposes it when the tab closes.
 */
@Service()
export class TableSessionsService {
  private readonly ipc = inject(SessionsIpcService);
  private readonly edits = inject(RowEditsIpcService);
  private readonly rowsIpc = inject(TableRowsIpcService);
  private readonly sessionState = inject(SessionStateService);
  private readonly tabs = inject(TabsService);
  private readonly preferences = inject(WorkspacePreferencesService);
  private readonly filterHistory = inject(FilterHistoryService);

  constructor() {
    // A table tab with pending grid edits asks before it closes.
    this.tabs.addCloseGuard((tabId) => this.get(tabId)?.locked() ?? false);
  }

  private readonly byId = linkedSignal<readonly WorkspaceTab[], ReadonlyMap<string, Entry>>({
    source: this.tabs.tabs,
    computation: (tabs, previous) => {
      const next = new Map<string, Entry>();
      for (const tab of tabs) {
        if (tab.kind !== 'table') {
          continue;
        }
        const kept = previous?.value.get(tab.id);
        next.set(tab.id, kept?.tab === tab ? kept : { tab, session: this.create(tab) });
      }
      return next;
    },
  });

  /** The session of the open table tab with this id; undefined for any other id. */
  get(tabId: string): TableSession | undefined {
    return this.byId().get(tabId)?.session;
  }

  private create(tab: TableTab): TableSession {
    return new TableSession(tab.table, {
      ipc: this.ipc,
      edits: this.edits,
      rowsIpc: this.rowsIpc,
      pageSize: () => this.preferences.pageSize(),
      sessionId: () => this.sessionState.sessionId(),
      updateTimeZone: (timeZone) => this.sessionState.updateTimeZone(timeZone),
      rememberFilter: (filter) => this.filterHistory.remember(tab.table, filter),
      newCountId: () => crypto.randomUUID(),
    });
  }
}
