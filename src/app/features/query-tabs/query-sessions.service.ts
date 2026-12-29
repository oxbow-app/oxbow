import { Service, WritableSignal, inject, linkedSignal } from '@angular/core';
import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';
import { QueryTab, WorkspaceTab } from '@tabs/models/workspace-tab';
import { TabsService } from '@tabs/tabs.service';
import { SchemaChangesService } from '@session/schema-changes.service';
import { SessionStateService } from '@session/session-state.service';
import { WorkspacePreferencesService } from '@shared/preferences/workspace-preferences.service';
import { PlanIpcService } from '@query-plan/ipc/plan-ipc.service';
import { RowEditsIpcService } from '@row-edits/ipc/row-edits-ipc.service';
import { ENGINE_TRAITS } from '@shared/engines/engine-traits';
import { SqlIpcService } from '@editor/ipc/sql-ipc.service';
import { QuerySession } from './query-session';

type Entry = { tab: QueryTab; generation: number; session: QuerySession };

/**
 * One `QuerySession` per open query tab. A session is created when its tab opens and keyed by the tab id
 * and the tabs' `generation`, so a retitled tab keeps its session while a reconnect that reuses the id
 * "query:1" gets a fresh one. The tab's component disposes it when the tab closes.
 */
@Service()
export class QuerySessionsService {
  private readonly ipc = inject(SessionsIpcService);
  private readonly edits = inject(RowEditsIpcService);
  private readonly plans = inject(PlanIpcService);
  private readonly sql = inject(SqlIpcService);
  private readonly sessionState = inject(SessionStateService);
  private readonly tabs = inject(TabsService);
  private readonly schemaChanges = inject(SchemaChangesService);
  private readonly preferences = inject(WorkspacePreferencesService);

  private readonly byId = linkedSignal<readonly WorkspaceTab[], ReadonlyMap<string, Entry>>({
    source: this.tabs.tabs,
    computation: (tabs, previous) => {
      const generation = this.tabs.generation();
      const next = new Map<string, Entry>();
      for (const tab of tabs) {
        if (tab.kind !== 'query') {
          continue;
        }
        const kept = previous?.value.get(tab.id);
        const same = kept !== undefined && kept.generation === generation;
        next.set(tab.id, same ? { ...kept, tab } : { tab, generation, session: this.create() });
      }
      return next;
    },
  });

  constructor() {
    // Closing the tab, disconnecting or switching database asks while a result holds unsaved grid edits.
    this.tabs.addCloseGuard((tabId) => (this.get(tabId)?.unsavedResults().length ?? 0) > 0);
  }

  /** The session of the open query tab with this id; undefined for any other id. */
  get(tabId: string): QuerySession | undefined {
    return this.byId().get(tabId)?.session;
  }

  /** The script of the open query tab with this id (`QUERY_SCRIPTS`). */
  scriptOf(tabId: string): WritableSignal<string> | undefined {
    return this.get(tabId)?.script;
  }

  private create(): QuerySession {
    return new QuerySession({
      ipc: this.ipc,
      edits: this.edits,
      plans: this.plans,
      defaultSchema: () => this.defaultSchema(),
      pageSize: () => this.preferences.pageSize(),
      sessionId: () => this.sessionState.sessionId(),
      updateTimeZone: (timeZone) => this.sessionState.updateTimeZone(timeZone),
      schemaChanged: () => this.schemaChanges.notify(),
      parameterNames: (statements) =>
        this.sql.statementParameters(
          this.sessionState.connection()?.engine ?? 'postgres',
          statements,
        ),
    });
  }

  /** The schema the connection's unqualified table names resolve to. */
  private defaultSchema(): string | null {
    const connection = this.sessionState.connection();
    if (connection === null) {
      return null;
    }
    return ENGINE_TRAITS[connection.engine].defaultSchema(connection.database);
  }
}
