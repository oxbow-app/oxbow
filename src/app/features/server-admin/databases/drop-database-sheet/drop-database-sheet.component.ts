import { Component, computed, input, output, signal } from '@angular/core';
import { FormField, form, submit } from '@angular/forms/signals';
import { DatabaseInfo } from '@core/ipc/sessions/database-info';
import { DATABASE_CHANGES } from '@server-admin/change-runners';
import { dropDatabaseSchema } from '@server-admin/databases/drop-database-schema';
import { DropDatabaseDraft } from '@server-admin/databases/models/database-drafts';
import { injectAdminChange } from '@server-admin/inject-admin-change';
import { DatabaseChange } from '@server-admin/ipc/admin-changes';
import { SqlPreviewComponent } from '@server-admin/sql-preview/sql-preview.component';
import { ButtonComponent } from '@shared/button/button.component';
import { KeepFocusDirective } from '@shared/button/keep-focus.directive';
import { FieldErrorComponent } from '@shared/field-error/field-error.component';
import { PopupButtonComponent } from '@shared/popup-button/popup-button.component';
import { SheetComponent } from '@shared/sheet/sheet.component';
import { TextFieldComponent } from '@shared/text-field/text-field.component';

/**
 * Drop Database…: drops a database of the server once its name is typed again. The database in use and the
 * server's own ones are not offered (the backend refuses them too). The SQL shows before it runs.
 */
@Component({
  selector: 'app-drop-database-sheet',
  imports: [
    ButtonComponent,
    KeepFocusDirective,
    FieldErrorComponent,
    FormField,
    PopupButtonComponent,
    SheetComponent,
    SqlPreviewComponent,
    TextFieldComponent,
  ],
  templateUrl: './drop-database-sheet.component.html',
  styleUrl: '../../admin-sheet.css',
})
export class DropDatabaseSheetComponent {
  /** The window's session; the change runs on a session opened beside it. */
  readonly sessionId = input.required<string>();
  readonly databases = input.required<readonly DatabaseInfo[]>();
  readonly readOnly = input(false);
  readonly dropped = output<void>();
  readonly cancelled = output<void>();

  private readonly droppable = computed(() =>
    this.databases()
      .filter((database) => !database.isCurrent && !database.isSystem)
      .map((database) => database.name),
  );

  private readonly draft = signal<DropDatabaseDraft>({ name: '', confirmation: '' });
  private readonly form = form(this.draft, dropDatabaseSchema);
  private readonly change = computed<DatabaseChange | undefined>(() => {
    const name = this.draft().name;
    return name === '' ? undefined : { kind: 'drop', name };
  });
  private readonly state = injectAdminChange(this.sessionId, this.change, DATABASE_CHANGES);

  private async drop(event: Event): Promise<void> {
    event.preventDefault();
    await submit(this.form, async () => {
      if (await this.state.apply()) {
        this.dropped.emit();
      }
      return undefined;
    });
  }
}
