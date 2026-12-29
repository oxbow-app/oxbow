import { Component, computed, inject, input, output } from '@angular/core';
import { NativeMenuIpcService } from '@core/ipc/app/native-menu-ipc.service';
import {
  LucideFolderPlus,
  LucideImport,
  LucidePlus,
  LucideRefreshCw,
  LucideWorkflow,
} from '@lucide/angular';
import { ImportSheetService } from '@data-import/import-sheet.service';
import { QueryFoldersService } from '@queries/query-folders.service';
import { SavedQueriesService } from '@queries/saved-queries.service';
import { QuerySortMenuComponent } from '@queries/query-sort-menu/query-sort-menu.component';
import { SavedQueryListComponent } from '@queries/saved-query-list/saved-query-list.component';
import { TableSelection } from '@schema/models/table-selection';
import { SchemaBrowserService } from '@schema/schema-browser.service';
import { schemaMenuItems } from '@schema/schema-tree/schema-menu-items';
import { refreshMenuItems } from '@schema/schema-tree/table-menu-items';
import { SchemaObjectsService } from '@schema/objects/schema-objects.service';
import { SchemaObjectsTreeComponent } from '@schema/objects/schema-objects-tree/schema-objects-tree.component';
import { SchemaTreeComponent } from '@schema/schema-tree/schema-tree.component';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { SidebarSectionId } from '@sidebar/models/sidebar-layout';
import { SectionDividerDirective } from '@sidebar/section-divider.directive';
import { SidebarLayoutService } from '@sidebar/sidebar-layout.service';
import { SidebarSectionComponent } from '@sidebar/sidebar-section/sidebar-section.component';

const ORDER: readonly SidebarSectionId[] = ['tables', 'views', 'objects', 'queries'];
const LABELS: Readonly<Record<SidebarSectionId, string>> = {
  tables: 'Tables',
  views: 'Views',
  objects: 'Objects',
  queries: 'Queries',
};

const NEW_TABLE_SQL = 'CREATE TABLE new_table (\n  id integer PRIMARY KEY\n);\n';
const NEW_VIEW_SQL = 'CREATE VIEW new_view AS\nSELECT 1;\n';

/**
 * The sidebar body: the Tables, Views and Queries sections, each collapsible and scrolling on its own.
 *
 * Expanded sections share the height by flex weight (`--grow-<id>`, from `SidebarLayoutService`) and
 * never grow past their content, so a short Views list leaves its space to Tables; collapsed ones keep
 * only their header, at the top or bottom. A divider between two expanded sections moves height from one
 * to the other.
 */
@Component({
  selector: 'app-sidebar',
  imports: [
    SidebarSectionComponent,
    SectionDividerDirective,
    SchemaTreeComponent,
    SchemaObjectsTreeComponent,
    SavedQueryListComponent,
    QuerySortMenuComponent,
    IconButtonComponent,
    LucideFolderPlus,
    LucideImport,
    LucidePlus,
    LucideRefreshCw,
    LucideWorkflow,
  ],
  providers: [SchemaBrowserService, SchemaObjectsService],
  templateUrl: './sidebar.component.html',
  styleUrl: './sidebar.component.css',
  host: {
    '[style.--grow-tables]': 'layout().weights.tables',
    '[style.--grow-views]': 'layout().weights.views',
    '[style.--grow-objects]': 'layout().weights.objects',
    '[style.--grow-queries]': 'layout().weights.queries',
  },
})
export class SidebarComponent {
  private readonly browser = inject(SchemaBrowserService);
  private readonly objects = inject(SchemaObjectsService);
  private readonly saved = inject(SavedQueriesService);
  private readonly folders = inject(QueryFoldersService);
  private readonly sections = inject(SidebarLayoutService);
  private readonly menus = inject(NativeMenuIpcService);
  private readonly imports = inject(ImportSheetService);

  /** The open session whose structure is shown; null while it opens, and Tables and Views show loading. */
  readonly sessionId = input.required<string | null>();
  /** The sidebar search text: filters tables, views, loaded columns and saved queries. */
  readonly filter = input('');

  /** A table or view was opened from the Tables or Views section. */
  readonly openTable = output<TableSelection>();

  /** A table or view was asked to open on its Structure view. */
  readonly openStructure = output<TableSelection>();
  /** A schema's diagram was asked for. */
  readonly openDiagram = output<string>();

  private readonly layout = this.sections.layout;
  private readonly collapsed = computed(() => this.layout().collapsed);

  /** For each expanded section, the next expanded one below it: where a divider goes. */
  private readonly dividerBelow = computed(() => {
    const collapsed = this.collapsed();
    const shown = ORDER.filter((id) => id !== 'objects' || this.objects.visible());
    const expanded = shown.filter((id) => !collapsed[id]);
    const below: Partial<Record<SidebarSectionId, SidebarSectionId>> = {};
    expanded.slice(0, -1).forEach((id, index) => (below[id] = expanded[index + 1]));
    return below;
  });
  private readonly labels = LABELS;

  private readonly needle = computed(() => this.filter().trim().toLowerCase());
  private readonly filtering = computed(() => this.needle() !== '');
  private readonly visibleQueries = computed(() => {
    const needle = this.needle();
    const all = this.saved.queries();
    return needle === '' ? all : all.filter((query) => query.name.toLowerCase().includes(needle));
  });

  /**
   * The schema the Open Diagram button opens: the selected table's, else the first one the Tables section lists
   * (a schema without tables, such as an empty `abm_horizon` before `public`, is not in the section, so opening it
   * would show an empty diagram), else the first one at all; null while the schema has not loaded.
   */
  private readonly diagramSchema = computed(() => {
    const selectedId = this.browser.selectedId();
    const selected = selectedId === null ? undefined : this.browser.tableOf(selectedId);
    return (
      selected?.schema ??
      this.browser.schemasWithTables()[0] ??
      this.browser.schemaNames()[0] ??
      null
    );
  });

  constructor() {
    this.browser.bind(this.sessionId, this.filter);
  }

  /**
   * Right-click on the Tables or Views header: a native menu with Refresh, and Open Diagram when the database
   * has a single schema (the tree then has no schema row to ask on).
   */
  private refreshMenu(event: MouseEvent): void {
    event.preventDefault();
    const refreshEnabled = !this.browser.isRefreshing();
    const refresh = () => this.browser.refresh();
    const [only, ...others] = this.browser.schemaNames();
    void this.menus.popup(
      only !== undefined && others.length === 0
        ? schemaMenuItems(
            () => this.openDiagram.emit(only),
            this.imports.available() ? () => this.importInto(only) : null,
            refresh,
            refreshEnabled,
          )
        : refreshMenuItems(refresh, refreshEnabled),
      { x: event.clientX, y: event.clientY },
    );
  }

  private openSchemaDiagram(): void {
    const schema = this.diagramSchema();
    if (schema !== null) {
      this.openDiagram.emit(schema);
    }
  }

  /**
   * The Tables header's Import Data: into the selected table, else into a new table of the schema the
   * diagram button would open.
   */
  private importData(): void {
    const selectedId = this.browser.selectedId();
    const selected = selectedId === null ? undefined : this.browser.tableOf(selectedId);
    if (selected?.kind === 'table') {
      this.importInto(selected.schema, selected.table);
      return;
    }
    const schema = this.diagramSchema();
    if (schema !== null) {
      this.importInto(schema);
    }
  }

  private importInto(schema: string, table: string | null = null): void {
    const sessionId = this.sessionId();
    if (sessionId === null) {
      return;
    }
    void this.imports.start(sessionId, schema, table, this.browser.tableNamesIn(schema));
  }

  private toggle(id: SidebarSectionId): void {
    this.sections.toggle(id);
  }

  private setWeights(weights: Partial<Record<SidebarSectionId, number>>): void {
    this.sections.setWeights(weights);
  }

  private resetWeights(): void {
    this.sections.setWeights({ tables: 1, views: 1, objects: 1, queries: 1 });
  }

  private newTable(): void {
    void this.saved.create({ sql: NEW_TABLE_SQL });
  }

  private newView(): void {
    void this.saved.create({ sql: NEW_VIEW_SQL });
  }

  private newFolder(): void {
    void this.folders.create();
  }

  private newQuery(): void {
    void this.saved.create({ rename: true });
  }
}
