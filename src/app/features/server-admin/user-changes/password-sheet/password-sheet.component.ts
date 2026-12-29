import { Component, computed, input, output, signal } from '@angular/core';
import { FormField, form, submit } from '@angular/forms/signals';
import { UserChange } from '@server-admin/ipc/admin-changes';
import { UserRef } from '@server-admin/ipc/server-user';
import { SqlPreviewComponent } from '@server-admin/sql-preview/sql-preview.component';
import { USER_CHANGES } from '@server-admin/change-runners';
import { injectAdminChange } from '@server-admin/inject-admin-change';
import { PasswordDraft } from '@server-admin/user-changes/models/user-change-drafts';
import { passwordSchema } from '@server-admin/user-changes/password-schema';
import { ButtonComponent } from '@shared/button/button.component';
import { KeepFocusDirective } from '@shared/button/keep-focus.directive';
import { FieldErrorComponent } from '@shared/field-error/field-error.component';
import { SheetComponent } from '@shared/sheet/sheet.component';
import { TextFieldComponent } from '@shared/text-field/text-field.component';

/** Change Password…: a new password for `user`, typed twice, with the SQL shown (password hidden) first. */
@Component({
  selector: 'app-password-sheet',
  imports: [
    ButtonComponent,
    KeepFocusDirective,
    FieldErrorComponent,
    FormField,
    SheetComponent,
    SqlPreviewComponent,
    TextFieldComponent,
  ],
  templateUrl: './password-sheet.component.html',
  styleUrl: '../../admin-sheet.css',
})
export class PasswordSheetComponent {
  readonly sessionId = input.required<string>();
  readonly user = input.required<UserRef>();
  readonly changed = output<void>();
  readonly cancelled = output<void>();

  private readonly draft = signal<PasswordDraft>({ password: '', confirmation: '' });
  private readonly form = form(this.draft, passwordSchema);
  private readonly heading = computed(() => `Change Password of “${this.user().name}”`);
  private readonly change = computed<UserChange | undefined>(() =>
    this.form().valid()
      ? { kind: 'setPassword', user: this.user(), password: this.draft().password }
      : undefined,
  );
  private readonly state = injectAdminChange(this.sessionId, this.change, USER_CHANGES);

  private async save(event: Event): Promise<void> {
    event.preventDefault();
    await submit(this.form, async () => {
      if (await this.state.apply()) {
        this.changed.emit();
      }
      return undefined;
    });
  }
}
