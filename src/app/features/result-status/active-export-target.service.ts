import { Service, computed, inject } from '@angular/core';
import { ExportTarget } from '@export/models/export-target';
import { TableViewsService } from '@structure/table-views.service';
import { TabsService } from '@tabs/tabs.service';
import { SessionStateService } from '@session/session-state.service';
import { QuerySessionsService } from '@query-tabs/query-sessions.service';
import { TableSessionsService } from '@table-tabs/table-sessions.service';

/**
 * What the status bar's Export button exports: the active query tab's selected result once it succeeded with
 * columns, or the active table tab's page while it shows Data. `null` when the active tab has nothing to export.
 */
@Service()
export class ActiveExportTargetService {
  private readonly sessionState = inject(SessionStateService);
  private readonly tabs = inject(TabsService);
  private readonly queries = inject(QuerySessionsService);
  private readonly tables = inject(TableSessionsService);
  private readonly views = inject(TableViewsService);

  readonly target = computed<ExportTarget | null>(() => {
    const tab = this.tabs.active();
    if (
      tab === null ||
      tab.kind === 'diagram' ||
      tab.kind === 'agent' ||
      tab.kind === 'server' ||
      tab.kind === 'search' ||
      tab.kind === 'definition'
    ) {
      return null;
    }
    if (tab.kind === 'query') {
      const result = this.queries.get(tab.id)?.selectedResult();
      if (
        result === null ||
        result === undefined ||
        result.run.status() !== 'succeeded' ||
        result.run.columns().length === 0
      ) {
        return null;
      }
      return {
        run: result.run,
        sessionId: this.sessionState.sessionId(),
        origin: { kind: 'query', sql: result.request.sql },
      };
    }
    const session = this.tables.get(tab.id);
    const run = session?.run();
    if (
      this.views.view(tab.id) === 'structure' ||
      run === null ||
      run === undefined ||
      session === undefined ||
      run.status() !== 'succeeded'
    ) {
      return null;
    }
    return {
      run,
      sessionId: this.sessionState.sessionId(),
      origin: { kind: 'table', table: tab.table, view: session.view() },
    };
  });
}
