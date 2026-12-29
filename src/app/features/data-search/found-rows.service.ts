import { Service, inject } from '@angular/core';
import { SearchMatch } from '@data-search/models/search-findings';
import { TableSessionsService } from '@table-tabs/table-sessions.service';
import { TabsService } from '@tabs/tabs.service';

/**
 * Opens the rows a search found: the table's tab (opened, or selected when it is open) filtered by the
 * search's condition, which stays in the filter field to edit or clear. A tab with unsaved edits keeps its
 * view.
 */
@Service()
export class FoundRowsService {
  private readonly tabs = inject(TabsService);
  private readonly tables = inject(TableSessionsService);

  open(match: SearchMatch): void {
    const tab = this.tabs.openTable({ schema: match.table.schema, table: match.table.table });
    this.tables.get(tab.id)?.filterBy(match.filter);
  }
}
