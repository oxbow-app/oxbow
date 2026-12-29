import { Component, computed, input, output, signal } from '@angular/core';
import { FormField, form, submit } from '@angular/forms/signals';
import { UserChange } from '@server-admin/ipc/admin-changes';
import { UserRef } from '@server-admin/ipc/server-user';
import { SqlPreviewComponent } from '@server-admin/sql-preview/sql-preview.component';
import { USER_CHANGES } from '@server-admin/change-runners';
import { injectAdminChange } from '@server-admin/inject-admin-change';
import { NewUserDraft } from '@server-admin/user-changes/models/user-change-drafts';
import { newUserSchema } from '@server-admin/user-changes/new-user-schema';
import { ButtonComponent } from '@shared/button/button.component';
import { KeepFocusDirective } from '@shared/button/keep-focus.directive';
import { FieldErrorComponent } from '@shared/field-error/field-error.component';
import { SheetComponent } from '@shared/sheet/sheet.component';
import { SwitchComponent } from '@shared/switch/switch.component';
import { TextFieldComponent } from '@shared/text-field/text-field.component';

/**
 * New User…: a user that can log in, with a password typed twice and, when asked, read access to the tables and
 * views the connection's login sees (the same grants as the agents' read-only user). The SQL shows before it
 * runs, with the password hidden; Oxbow runs it itself, so the password never reaches the query history.
 */
@Component({
  selector: 'app-new-user-sheet',
  imports: [
    ButtonComponent,
    KeepFocusDirective,
    FieldErrorComponent,
    FormField,
    SheetComponent,
    SqlPreviewComponent,
    SwitchComponent,
    TextFieldComponent,
  ],
  templateUrl: './new-user-sheet.component.html',
  styleUrl: '../../admin-sheet.css',
})
export class NewUserSheetComponent {
  /** The Users tab's own session, which runs the change. */
  readonly sessionId = input.required<string>();
  /** Whether users are `user@host` accounts, so the sheet asks for the host. */
  readonly userHosts = input.required<boolean>();
  readonly created = output<UserRef>();
  readonly cancelled = output<void>();

  private readonly draft = signal<NewUserDraft>({
    name: '',
    host: '%',
    readOnly: false,
    credentials: { password: '', confirmation: '' },
  });
  private readonly form = form(this.draft, newUserSchema(this.userHosts));
  private readonly user = computed<UserRef>(() => ({
    name: this.draft().name.trim(),
    host: this.userHosts() ? this.draft().host.trim() : null,
  }));
  private readonly change = computed<UserChange | undefined>(() =>
    this.form().valid()
      ? {
          kind: 'create',
          user: this.user(),
          password: this.draft().credentials.password,
          readOnly: this.draft().readOnly,
        }
      : undefined,
  );
  private readonly state = injectAdminChange(this.sessionId, this.change, USER_CHANGES);

  private async create(event: Event): Promise<void> {
    event.preventDefault();
    await submit(this.form, async () => {
      if (await this.state.apply()) {
        this.created.emit(this.user());
      }
      return undefined;
    });
  }
}
