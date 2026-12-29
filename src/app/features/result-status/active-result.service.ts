import { Service, computed, inject } from '@angular/core';
import { TabsService } from '@tabs/tabs.service';
import { TableViewsService } from '@structure/table-views.service';
import { QuerySessionsService } from '@query-tabs/query-sessions.service';
import { ActiveResultState } from '@result-status/models/active-result-state';
import { TableSessionsService } from '@table-tabs/table-sessions.service';

/**
 * The result shown in the active tab, for the status bar: a query tab's selected result tab (none while
 * Messages is selected) or a table tab's page (none while it shows Structure).
 */
@Service()
export class ActiveResultService {
  private readonly tabs = inject(TabsService);
  private readonly queries = inject(QuerySessionsService);
  private readonly tables = inject(TableSessionsService);
  private readonly views = inject(TableViewsService);

  readonly state = computed<ActiveResultState | null>(() => {
    const tab = this.tabs.active();
    if (
      tab === null ||
      tab.kind === 'diagram' ||
      tab.kind === 'agent' ||
      tab.kind === 'server' ||
      tab.kind === 'search'
    ) {
      return null;
    }
    if (tab.kind === 'query') {
      const result = this.queries.get(tab.id)?.selectedResult();
      return result
        ? { run: result.run, locked: false, transposed: result.transposed, rowCount: null }
        : null;
    }
    if (this.views.view(tab.id) === 'structure') {
      return null;
    }
    const session = this.tables.get(tab.id);
    const run = session?.run();
    return session && run
      ? {
          run,
          locked: session.locked(),
          transposed: session.transposed,
          rowCount: session.rowCount,
        }
      : null;
  });
}
