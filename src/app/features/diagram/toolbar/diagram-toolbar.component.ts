import { SessionStateService } from '@session/session-state.service';
import { ENGINE_TRAITS } from '@shared/engines/engine-traits';
import { Component, computed, inject, input, signal } from '@angular/core';
import {
  LucideFunnel,
  LucideImageDown,
  LucideKeyRound,
  LucideLayoutGrid,
  LucideMaximize,
  LucideMinus,
  LucidePlus,
  LucideTableProperties,
  LucideUndo2,
  LucideWorkflow,
} from '@lucide/angular';
import { unusedName } from '@diagram/changes/unused-name';
import { DiagramSessionsService } from '@diagram/diagram-sessions.service';
import { DiagramExportSheetComponent } from '@diagram/export/export-sheet/diagram-export-sheet.component';
import { ButtonComponent } from '@shared/button/button.component';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { TextFieldComponent } from '@shared/text-field/text-field.component';
import { DiagramTab } from '@tabs/models/workspace-tab';

/** How much a zoom button step zooms. */
const ZOOM_STEP = 1.2;

/**
 * The toolbar of a diagram tab: the schema, a filter, Keys Only, New Table and Undo for schema changes, Auto
 * Layout, Export…, zoom and Fit.
 */
@Component({
  selector: 'app-diagram-toolbar',
  imports: [
    ButtonComponent,
    DiagramExportSheetComponent,
    IconButtonComponent,
    TextFieldComponent,
    LucideFunnel,
    LucideImageDown,
    LucideKeyRound,
    LucideLayoutGrid,
    LucideMaximize,
    LucideMinus,
    LucidePlus,
    LucideTableProperties,
    LucideUndo2,
    LucideWorkflow,
  ],
  templateUrl: './diagram-toolbar.component.html',
  styleUrl: './diagram-toolbar.component.css',
})
export class DiagramToolbarComponent {
  private readonly sessionState = inject(SessionStateService);
  private readonly newKeyType = computed(() => {
    const connection = this.sessionState.connection();
    return ENGINE_TRAITS[connection?.engine ?? 'postgres'].newKeyType;
  });
  private readonly sessions = inject(DiagramSessionsService);

  readonly tab = input.required<DiagramTab>();

  /** Whether the Export… sheet is open. */
  private readonly exporting = signal(false);

  private readonly session = computed(() => this.sessions.get(this.tab().id));
  private readonly zoomLabel = computed(
    () => `${Math.round((this.session()?.viewport().zoom ?? 1) * 100)} %`,
  );
  private readonly ready = computed(() => this.session()?.status().kind === 'loaded');
  private readonly zoomStep = ZOOM_STEP;

  /** Whether schema changes can be made now: loaded, not applying, and not on a read-only connection. */
  private readonly editable = computed(() => this.ready() && (this.session()?.editable() ?? false));

  /**
   * Adds a table with an `id` primary key to the pending changes and selects it, so the inspector shows it to
   * name and fill in.
   */
  private newTable(): void {
    const session = this.session();
    if (session === undefined) {
      return;
    }
    const table = unusedName(
      'new_table',
      session.tables().map((existing) => existing.name),
    );
    session.change({
      kind: 'createTable',
      table,
      columns: [
        {
          name: 'id',
          dataType: this.newKeyType(),
          nullable: false,
          default: null,
          autoIncrement: true,
          onUpdate: null,
          comment: null,
          collation: null,
        },
      ],
      primaryKey: ['id'],
    });
    session.selected.set(table);
  }

  private setFilter(event: Event): void {
    this.session()?.filter.set((event.target as HTMLInputElement).value);
  }
}
