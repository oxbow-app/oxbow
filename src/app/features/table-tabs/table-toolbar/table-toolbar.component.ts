import { Component, computed, inject, input, viewChild } from '@angular/core';
import {
  LucideChevronRight,
  LucideColumns3Cog,
  LucideEye,
  LucideLayers,
  LucideRefreshCw,
  LucideSearch,
  LucideTable2,
} from '@lucide/angular';
import { ButtonComponent } from '@shared/button/button.component';
import { TableTab } from '@tabs/models/workspace-tab';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { TableViewsService } from '@structure/table-views.service';
import { TableFilterFieldComponent } from '@table-tabs/table-filter-field/table-filter-field.component';
import { isFocusTableFilter } from '@table-tabs/table-filter-field/is-focus-table-filter';
import { PLATFORM } from '@shared/platform/platform.token';
import { formatShortcut } from '@shared/platform/format-shortcut';
import { TableSessionsService } from '@table-tabs/table-sessions.service';

/**
 * The window toolbar while a table tab is active: schema and table, the `WHERE` filter and Find Column (rows
 * view only), whether it can be edited, the Table Structure toggle, Refresh. A long name is cut to leave the
 * filter room; its tooltip has the whole name.
 */
@Component({
  selector: 'app-table-toolbar',
  imports: [
    ButtonComponent,
    TableFilterFieldComponent,
    IconButtonComponent,
    LucideChevronRight,
    LucideColumns3Cog,
    LucideEye,
    LucideLayers,
    LucideRefreshCw,
    LucideSearch,
    LucideTable2,
  ],
  templateUrl: './table-toolbar.component.html',
  styleUrl: './table-toolbar.component.css',
  host: { '(document:keydown)': 'onKeydown($event)' },
})
export class TableToolbarComponent {
  private readonly sessions = inject(TableSessionsService);
  private readonly views = inject(TableViewsService);

  private readonly platform = inject(PLATFORM);

  readonly tab = input.required<TableTab>();

  private readonly findColumnTitle = `Find a column by name (${formatShortcut('Mod+J', this.platform)} in the grid)`;

  /** Absent in the Structure view, which has no filter. */
  private readonly filterField = viewChild(TableFilterFieldComponent);

  /** The schema and table, for the tooltip of a name the toolbar cut. */
  private readonly fullName = computed(() => {
    const { schema, table } = this.tab().table;
    return schema ? `${schema}.${table}` : table;
  });

  private readonly session = computed(() => this.sessions.get(this.tab().id));
  private readonly showingStructure = computed(
    () => this.views.view(this.tab().id) === 'structure',
  );
  private readonly canRefresh = computed(() => {
    if (this.showingStructure()) {
      return true;
    }
    const session = this.session();
    const status = session?.run()?.status();
    return session !== undefined && status !== 'running' && !session.locked();
  });
  /** Find Column needs the rows view with a grid to search. */
  private readonly canFindColumn = computed(
    () => !this.showingStructure() && (this.session()?.shown()?.run.columns().length ?? 0) > 0,
  );
  /** Why the grid is read-only: only tables with a primary key can be edited. */
  private readonly readOnlyHint = computed(() => {
    const run = this.session()?.run();
    if (this.showingStructure()) {
      return null;
    }
    if (run === null || run === undefined || run.status() !== 'succeeded' || run.editable()) {
      return null;
    }
    return 'Read-only: no primary key';
  });

  /** Refresh acts on what the tab shows: the page of rows, or the structure. */
  private refresh(): void {
    if (this.showingStructure()) {
      this.views.reload(this.tab().id);
      return;
    }
    this.session()?.refresh();
  }

  private findColumn(): void {
    this.session()?.findingColumn.set(true);
  }

  /** ⌘L puts the caret in the filter of the active table tab. */
  private onKeydown(event: KeyboardEvent): void {
    const field = this.filterField();
    if (field === undefined || !isFocusTableFilter(event, this.platform)) {
      return;
    }
    event.preventDefault();
    field.focus();
  }
}
