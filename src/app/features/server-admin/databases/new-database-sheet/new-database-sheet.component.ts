import { Component, computed, inject, input, output, resource, signal } from '@angular/core';
import { FormField, form, submit } from '@angular/forms/signals';
import { DATABASE_CHANGES } from '@server-admin/change-runners';
import { NewDatabaseDraft } from '@server-admin/databases/models/database-drafts';
import { newDatabaseSchema } from '@server-admin/databases/new-database-schema';
import { injectAdminChange } from '@server-admin/inject-admin-change';
import { DatabaseChange } from '@server-admin/ipc/admin-changes';
import { ServerAdminIpcService } from '@server-admin/ipc/server-admin-ipc.service';
import { SqlPreviewComponent } from '@server-admin/sql-preview/sql-preview.component';
import { ButtonComponent } from '@shared/button/button.component';
import { KeepFocusDirective } from '@shared/button/keep-focus.directive';
import { FieldErrorComponent } from '@shared/field-error/field-error.component';
import { PopupButtonComponent } from '@shared/popup-button/popup-button.component';
import { SheetComponent } from '@shared/sheet/sheet.component';
import { TextFieldComponent } from '@shared/text-field/text-field.component';

/**
 * New Database…: a database on the connection's server, with an owner (PostgreSQL) and an encoding or character
 * set when chosen. The SQL shows before it runs. On a read-only connection the sheet says why it can't.
 */
@Component({
  selector: 'app-new-database-sheet',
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
  templateUrl: './new-database-sheet.component.html',
  styleUrl: '../../admin-sheet.css',
})
export class NewDatabaseSheetComponent {
  private readonly ipc = inject(ServerAdminIpcService);

  /** The window's session; the change runs on a session opened beside it. */
  readonly sessionId = input.required<string>();
  readonly readOnly = input(false);
  readonly created = output<string>();
  readonly cancelled = output<void>();

  private readonly options = resource({
    params: () => this.sessionId(),
    loader: ({ params }) => this.ipc.options(params),
  });
  private readonly encodings = computed(() =>
    this.options.hasValue() ? this.options.value().encodings : [],
  );
  private readonly hasOwner = computed(
    () => this.options.hasValue() && this.options.value().databaseOwner,
  );

  private readonly draft = signal<NewDatabaseDraft>({ name: '', owner: '', encoding: '' });
  private readonly form = form(this.draft, newDatabaseSchema);
  private readonly change = computed<DatabaseChange | undefined>(() => {
    const { name, owner, encoding } = this.draft();
    if (!this.form().valid()) {
      return undefined;
    }
    return {
      kind: 'create',
      name,
      owner: this.hasOwner() && owner.trim() !== '' ? owner.trim() : null,
      encoding: encoding === '' ? null : encoding,
    };
  });
  private readonly state = injectAdminChange(this.sessionId, this.change, DATABASE_CHANGES);

  private async create(event: Event): Promise<void> {
    event.preventDefault();
    await submit(this.form, async () => {
      if (await this.state.apply()) {
        this.created.emit(this.draft().name);
      }
      return undefined;
    });
  }
}
