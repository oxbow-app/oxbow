import { Component, computed, inject } from '@angular/core';
import { Menu, MenuContent, MenuItem, MenuTrigger } from '@angular/aria/menu';
import { LucideArrowDownUp, LucideCheck } from '@lucide/angular';
import { QuerySort } from '@queries/models/query-sort';
import { SavedQueriesService } from '@queries/saved-queries.service';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';

const LABELS: Record<QuerySort, string> = {
  manual: 'Manual',
  newest: 'Newest First',
  name: 'Name',
};

/**
 * The sort button of the Queries section header and its menu (Angular Aria, anchored with the shared
 * `ox-anchored` rule). The chosen sort is checked and remembered per connection by `SavedQueriesService`.
 */
@Component({
  selector: 'app-query-sort-menu',
  imports: [
    Menu,
    MenuContent,
    MenuItem,
    MenuTrigger,
    IconButtonComponent,
    LucideArrowDownUp,
    LucideCheck,
  ],
  templateUrl: './query-sort-menu.component.html',
  styleUrl: './query-sort-menu.component.css',
})
export class QuerySortMenuComponent {
  private readonly saved = inject(SavedQueriesService);

  private readonly options = (Object.keys(LABELS) as QuerySort[]).map((sort) => ({
    sort,
    label: LABELS[sort],
  }));
  private readonly label = computed(() => `Sort Queries (${LABELS[this.saved.sort()]})`);

  private select(sort: QuerySort | undefined): void {
    if (sort !== undefined) {
      this.saved.setSort(sort);
    }
  }
}
