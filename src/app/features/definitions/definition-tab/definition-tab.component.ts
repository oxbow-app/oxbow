import { Component, computed, effect, inject, input, signal, untracked } from '@angular/core';
import { LucideTriangleAlert } from '@lucide/angular';
import { DefinitionSessionsService } from '@definitions/definition-sessions.service';
import { SqlEditorComponent } from '@editor/sql-editor/sql-editor.component';
import { McpAccessService } from '@mcp/mcp-access.service';
import { PendingSql } from '@row-edits/models/pending-sql';
import { PendingChangesBarComponent } from '@row-edits/pending-changes-bar/pending-changes-bar.component';
import { SessionStateService } from '@session/session-state.service';
import { ButtonComponent } from '@shared/button/button.component';
import { ConfirmSheetComponent } from '@shared/confirm-sheet/confirm-sheet.component';
import { ENGINE_TRAITS } from '@shared/engines/engine-traits';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { DefinitionTab } from '@tabs/models/workspace-tab';

/**
 * A definition tab: the `CREATE` script of a function, procedure or trigger in the editor, loaded when the tab
 * first shows. Edits wait in the pending changes bar, where Preview SQL shows what Apply runs; a line the
 * server rejects is marked in the editor. On an engine that replaces the object by dropping it first the tab
 * says so, a read-only connection says why it can't apply, and a protected one asks before applying.
 */
@Component({
  selector: 'app-definition-tab',
  imports: [
    ButtonComponent,
    ConfirmSheetComponent,
    ErrorMessageComponent,
    LucideTriangleAlert,
    PendingChangesBarComponent,
    SqlEditorComponent,
  ],
  templateUrl: './definition-tab.component.html',
  styleUrl: './definition-tab.component.css',
})
export class DefinitionTabComponent {
  private readonly sessions = inject(DefinitionSessionsService);
  private readonly sessionState = inject(SessionStateService);
  private readonly access = inject(McpAccessService);

  readonly tab = input.required<DefinitionTab>();

  private readonly session = computed(() => this.sessions.get(this.tab().id));
  private readonly engine = computed(() => this.sessionState.connection()?.engine ?? 'postgres');
  private readonly readOnly = this.sessionState.readOnly;
  /** The engine drops the object before creating it again (MySQL), so a failure is not rolled back. */
  private readonly dropsFirst = computed(() => !ENGINE_TRAITS[this.engine()].transactionalDdl);
  private readonly protectedConnection = computed(() => {
    const connection = this.sessionState.connection();
    return connection !== null && this.access.rowOf(connection.id)?.protected === true;
  });

  private readonly loadError = computed(() => {
    const status = this.session()?.status();
    return status?.kind === 'failed' ? describeIpcError(status.error) : null;
  });
  private readonly applyError = computed(() => {
    const applying = this.session()?.applying();
    return applying?.kind === 'failed' ? describeIpcError(applying.error) : null;
  });
  /** Preview SQL in the bar: a new source whenever the draft changes. */
  private readonly pendingSql = computed<PendingSql | null>(() => {
    const session = this.session();
    if (session === undefined || !session.edited()) {
      return null;
    }
    session.draft();
    return { engine: this.engine(), load: () => session.preview() };
  });
  /** Set while a protected connection asks before Apply. */
  private readonly confirming = signal(false);
  private readonly confirmHeading = computed(
    () => `Apply the new definition of ${this.tab().title}?`,
  );

  constructor() {
    effect(() => {
      const session = this.session();
      untracked(() => session?.open());
    });
  }

  /** Applies the draft, asking first on a protected connection. */
  private apply(): void {
    if (this.protectedConnection()) {
      this.confirming.set(true);
      return;
    }
    void this.session()?.apply();
  }

  private confirmApply(): void {
    this.confirming.set(false);
    void this.session()?.apply();
  }
}
