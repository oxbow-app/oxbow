import { Component, computed, inject, input, resource } from '@angular/core';
import { LucideLoaderCircle } from '@lucide/angular';
import { IpcError } from '@core/ipc/errors/ipc-error';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { StructureIpcService } from '@structure/ipc/structure-ipc.service';
import { ButtonComponent } from '@shared/button/button.component';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { TableTab } from '@tabs/models/workspace-tab';
import { SessionStateService } from '@session/session-state.service';
import { toConstraintRows } from '@structure/format/to-constraint-rows';
import { ColumnsTableComponent } from '@structure/sections/columns-table/columns-table.component';
import { ConstraintsTableComponent } from '@structure/sections/constraints-table/constraints-table.component';
import { DdlBlockComponent } from '@structure/sections/ddl-block/ddl-block.component';
import { IndexesTableComponent } from '@structure/sections/indexes-table/indexes-table.component';
import { KeysTableComponent } from '@structure/sections/keys-table/keys-table.component';
import { StructureSectionComponent } from '@structure/sections/structure-section/structure-section.component';
import { TriggersTableComponent } from '@structure/sections/triggers-table/triggers-table.component';
import { TableViewsService } from '@structure/table-views.service';

/**
 * The Structure view of a table tab: columns, indexes, foreign keys both ways, constraints, triggers and DDL,
 * or a view's columns and definition. Read-only. It loads when first shown and again on Refresh.
 */
@Component({
  selector: 'app-table-structure',
  imports: [
    ButtonComponent,
    ColumnsTableComponent,
    ConstraintsTableComponent,
    DdlBlockComponent,
    ErrorMessageComponent,
    IndexesTableComponent,
    KeysTableComponent,
    StructureSectionComponent,
    TriggersTableComponent,
    LucideLoaderCircle,
  ],
  templateUrl: './table-structure.component.html',
  styleUrl: './table-structure.component.css',
})
export class TableStructureComponent {
  private readonly ipc = inject(StructureIpcService);
  private readonly sessionState = inject(SessionStateService);
  private readonly views = inject(TableViewsService);

  readonly tab = input.required<TableTab>();

  /**
   * A number, so the load depends on this tab's refreshes only: `revision` reads the views of every tab, which
   * change with any tab opened, closed or switched to Data.
   */
  private readonly revision = computed(() => this.views.revision(this.tab().id));

  private readonly load = resource({
    params: () => {
      const sessionId = this.sessionState.sessionId();
      if (sessionId === null) {
        return undefined;
      }
      const { schema, table } = this.tab().table;
      return {
        sessionId,
        schema: schema ?? '',
        table,
        revision: this.revision(),
      };
    },
    loader: ({ params }) =>
      this.ipc.loadTableStructure(params.sessionId, params.schema, params.table),
  });

  private readonly structure = computed(() =>
    this.load.hasValue() ? this.load.value() : undefined,
  );
  /** `resource` wraps a rejection that is not an `Error` and keeps it as `cause`. */
  private readonly loadError = computed(() => {
    const error = this.load.error();
    if (error === undefined) {
      return null;
    }
    const ipcError: IpcError = toIpcError(error.cause ?? error);
    return describeIpcError(ipcError);
  });
  private readonly isView = computed(() => {
    const kind = this.structure()?.kind;
    return kind === 'view' || kind === 'materializedView';
  });
  private readonly constraints = computed(() => {
    const structure = this.structure();
    // The primary key and unique constraints show in Indexes, which lists the index behind each of them.
    return structure === undefined
      ? []
      : toConstraintRows(structure).filter((row) => row.kind === 'Check');
  });
  private readonly viewDefinition = computed(() => this.structure()?.viewDefinition?.trim() ?? '');
  private readonly engine = computed<EngineKind>(
    () => this.sessionState.connection()?.engine ?? 'postgres',
  );
}
