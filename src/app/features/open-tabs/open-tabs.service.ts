import { Service, computed, effect, inject, signal, untracked } from '@angular/core';
import { ConnectionConfig } from '@connections/ipc/connection-config';
import { OpenTab, OpenTabs } from '@open-tabs/ipc/open-tabs';
import { SavedQuery } from '@queries/ipc/saved-query';
import { SavedQueriesIpcService } from '@queries/ipc/saved-queries-ipc.service';
import { OpenTabsIpcService } from '@open-tabs/ipc/open-tabs-ipc.service';
import { SavedQueriesService } from '@queries/saved-queries.service';
import { toOpenTab } from '@open-tabs/to-open-tab';
import { queryTabId } from '@tabs/query-tab-id';
import { TabsService } from '@tabs/tabs.service';
import { ConnectReason } from '@session/models/workspace-hooks';
import { SessionStateService } from '@session/session-state.service';
import { SqlFilesService } from '@sql-files/sql-files.service';

/**
 * Remembers which tabs a connection had open (saved queries, files and tables, in order, and the selected one) and
 * reopens them the next time it connects. The layout is kept by the backend next to the saved queries, so it
 * follows the connection and survives a reinstall of the webview, unlike browser storage.
 *
 * Changes are written as they happen, but only once the tabs of last time are back (`restoredFor`), so the
 * empty workspace of a connect in progress never overwrites the saved layout. When the layout cannot be read
 * nothing is written this session, so a broken file is never replaced by an empty one.
 */
@Service()
export class OpenTabsService {
  private readonly ipc = inject(OpenTabsIpcService);
  private readonly savedIpc = inject(SavedQueriesIpcService);
  private readonly sessionState = inject(SessionStateService);
  private readonly tabs = inject(TabsService);
  private readonly saved = inject(SavedQueriesService);
  private readonly files = inject(SqlFilesService);

  /** The connection whose tabs are back and whose changes are written. */
  private readonly restoredFor = signal<string | null>(null);
  private lastWritten = '';
  private writes: Promise<unknown> = Promise.resolve();

  private readonly layout = computed<OpenTabs>(() => {
    // Only the tabs that are remembered, so the active index points into the same list.
    const tabs = this.tabs.tabs().filter((tab) => toOpenTab(tab) !== null);
    const activeId = this.tabs.activeId();
    const index = tabs.findIndex((tab) => tab.id === activeId);
    return {
      tabs: tabs.map(toOpenTab).filter((tab) => tab !== null),
      active: index === -1 ? null : index,
    };
  });

  constructor() {
    // At startup the workspace shows the connection while it opens, so its tabs come back then, once.
    this.sessionState.onOpening((connection) => this.restore(connection, 'connect'));
    this.sessionState.onConnected(async (connection, reason) => {
      if (reason === 'connect' && this.restoredFor() === connection.id) {
        return;
      }
      await this.restore(connection, reason);
    });
    this.sessionState.onLeaving(async () => this.restoredFor.set(null));
    effect(() => {
      const layout = this.layout();
      const connectionId = this.sessionState.connection()?.id ?? null;
      if (connectionId !== null && connectionId === this.restoredFor()) {
        untracked(() => this.write(connectionId, layout));
      }
    });
  }

  /** Reopens the connection's tabs in order and selects the one that was active. Nothing to restore: no tabs. */
  private async restore(connection: ConnectionConfig, reason: ConnectReason): Promise<void> {
    const [layout, queries] = await Promise.all([
      this.ipc.loadOpenTabs(connection.id),
      this.savedIpc.list(connection.id),
    ]);
    const queryById = new Map(queries.map((query) => [query.id, query]));
    let activeId: string | undefined;
    for (const [index, tab] of layout.tabs.entries()) {
      // After a database switch the remembered tables and diagrams belong to the other database.
      const belongsToDatabase = tab.kind === 'table' || tab.kind === 'diagram';
      const id = reason === 'switch' && belongsToDatabase ? undefined : this.reopen(tab, queryById);
      if (index === layout.active) {
        activeId = id;
      }
    }
    if (activeId !== undefined) {
      this.tabs.select(activeId);
    }
    this.lastWritten = JSON.stringify(this.layout());
    this.restoredFor.set(connection.id);
  }

  /** Opens one remembered tab and returns its tab id; undefined for a query that no longer exists. */
  private reopen(tab: OpenTab, queries: ReadonlyMap<string, SavedQuery>): string | undefined {
    if (tab.kind === 'table') {
      return this.tabs.openTable({ schema: tab.schema, table: tab.table }, tab.tableKind).id;
    }
    if (tab.kind === 'diagram') {
      return this.tabs.openDiagram(tab.schema).id;
    }
    if (tab.kind === 'file') {
      return this.files.openPath(tab.path);
    }
    const query = queries.get(tab.queryId);
    if (query === undefined) {
      return undefined;
    }
    this.saved.open(query);
    return queryTabId(query.id);
  }

  /** Writes the layout unless it is what was written last; a failure is ignored, the next change retries. */
  private write(connectionId: string, layout: OpenTabs): void {
    const json = JSON.stringify(layout);
    if (json === this.lastWritten) {
      return;
    }
    this.lastWritten = json;
    this.writes = this.writes
      .then(() => this.ipc.saveOpenTabs(connectionId, layout))
      .catch(() => {
        this.lastWritten = '';
      });
  }
}
