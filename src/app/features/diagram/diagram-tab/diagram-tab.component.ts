import { Component, computed, effect, inject, input, signal, untracked } from '@angular/core';
import { DiagramCanvasComponent } from '@diagram/canvas/diagram-canvas.component';
import { applyPrompt } from '@diagram/changes/apply-prompt';
import { ENGINE_TRAITS } from '@shared/engines/engine-traits';
import { countDrops } from '@diagram/changes/count-drops';
import { DiagramSessionsService } from '@diagram/diagram-sessions.service';
import { ForeignKeySheetComponent } from '@diagram/foreign-key-sheet/foreign-key-sheet.component';
import { InspectorWidthService } from '@diagram/inspector/inspector-width.service';
import { TableInspectorComponent } from '@diagram/inspector/table-inspector/table-inspector.component';
import { PendingChangesBarComponent } from '@row-edits/pending-changes-bar/pending-changes-bar.component';
import { PendingSql } from '@row-edits/models/pending-sql';
import { ButtonComponent } from '@shared/button/button.component';
import { ConfirmSheetComponent } from '@shared/confirm-sheet/confirm-sheet.component';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { LinkRequest } from '@diagram/models/link-request';
import { DiagramTab } from '@tabs/models/workspace-tab';
import { TabsService } from '@tabs/tabs.service';
import { SchemaChangesService } from '@session/schema-changes.service';
import { SessionStateService } from '@session/session-state.service';
import { TableViewsService } from '@structure/table-views.service';
import { WidthHandleDirective } from '@shared/width-handle/width-handle.directive';
import { isPrimaryModifier } from '@shared/platform/is-primary-modifier';
import { PLATFORM } from '@shared/platform/platform.token';

/**
 * A diagram tab: the schema's tables and their foreign keys on the canvas, loaded when the tab first shows
 * and again whenever the schema changes (Refresh, or a statement that changed it). The selected table opens
 * in the inspector beside the canvas, where its structure is edited; the edits wait in the pending changes
 * bar until Apply, which asks first when the batch drops tables or columns.
 */
@Component({
  selector: 'app-diagram-tab',
  imports: [
    ButtonComponent,
    ConfirmSheetComponent,
    DiagramCanvasComponent,
    ErrorMessageComponent,
    ForeignKeySheetComponent,
    PendingChangesBarComponent,
    TableInspectorComponent,
    WidthHandleDirective,
  ],
  host: {
    '(keydown.meta.z)': 'undoFromKeyboard($event)',
    '(keydown.control.z)': 'undoFromKeyboard($event)',
  },
  templateUrl: './diagram-tab.component.html',
  styleUrl: './diagram-tab.component.css',
})
export class DiagramTabComponent {
  private readonly sessions = inject(DiagramSessionsService);
  private readonly tabs = inject(TabsService);
  private readonly views = inject(TableViewsService);
  private readonly changes = inject(SchemaChangesService);
  private readonly sessionState = inject(SessionStateService);
  private readonly inspectorWidth = inject(InspectorWidthService);
  private readonly platform = inject(PLATFORM);

  readonly tab = input.required<DiagramTab>();

  private readonly session = computed(() => this.sessions.get(this.tab().id));
  private readonly error = computed(() => {
    const status = this.session()?.status();
    return status?.kind === 'failed' ? describeIpcError(status.error) : null;
  });

  /** The table shown in the inspector: the selected one, while the diagram has it. */
  private readonly inspected = computed(() => {
    const session = this.session();
    const selected = session?.selected() ?? null;
    return selected !== null && session?.tables().some((table) => table.name === selected)
      ? selected
      : null;
  });
  private readonly applyError = computed(() => {
    const applying = this.session()?.applying();
    return applying?.kind === 'failed' ? describeIpcError(applying.error) : null;
  });
  private readonly engine = computed(() => this.sessionState.connection()?.engine ?? 'postgres');
  /** Preview SQL in the bar: a new source whenever the pending list changes. */
  private readonly pendingSql = computed<PendingSql | null>(() => {
    const session = this.session();
    if (session === undefined || session.pending().length === 0) {
      return null;
    }
    return {
      engine: this.engine(),
      load: () =>
        session.preview().then((statements) => statements.map(({ sql }) => `${sql};`).join('\n\n')),
    };
  });
  /** The question before an Apply that drops tables or columns, while it is asked. */
  private readonly asking = signal<{ heading: string; message: string } | null>(null);
  /** A foreign key dragged between two columns, while the sheet asks for its name and actions. */
  private readonly linking = signal<LinkRequest | null>(null);

  constructor() {
    effect(() => {
      const session = this.session();
      untracked(() => session?.open());
    });
    this.changes.onChange((origin) => {
      const session = this.session();
      // The session that applied the change has already loaded the schema again.
      if (session !== undefined && origin !== session) {
        void session.load();
      }
    });
  }

  /** Applies the pending changes, asking first when they drop tables or columns. */
  private apply(): void {
    const session = this.session();
    if (session === undefined) {
      return;
    }
    const prompt = applyPrompt(
      countDrops(session.pending()),
      ENGINE_TRAITS[this.engine()].transactionalDdl,
    );
    if (prompt === null) {
      void session.apply();
      return;
    }
    this.asking.set(prompt);
  }

  private confirmApply(): void {
    this.asking.set(null);
    void this.session()?.apply();
  }

  /**
   * ⌘Z (Ctrl+Z on Windows and Linux) outside a text field takes the last schema change back; in a field it stays
   * the field's undo.
   */
  private undoFromKeyboard(event: Event): void {
    if (!(event instanceof KeyboardEvent) || !isPrimaryModifier(event, this.platform)) {
      return;
    }
    const target = event.target as HTMLElement;
    if (target.closest('input, textarea, select, [contenteditable]') !== null) {
      return;
    }
    const session = this.session();
    if (session === undefined || !session.canUndo()) {
      return;
    }
    event.preventDefault();
    session.undo();
  }

  private retry(): void {
    void this.session()?.load();
  }

  private open({ table, structure }: { table: string; structure: boolean }): void {
    const kind = this.session()
      ?.tables()
      .find((candidate) => candidate.name === table)?.kind;
    const tab = this.tabs.openTable({ schema: this.tab().schema, table }, kind ?? 'table');
    if (structure) {
      this.views.show(tab.id, 'structure');
    }
  }
}
