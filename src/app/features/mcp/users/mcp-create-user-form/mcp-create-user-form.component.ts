import { Component, inject, input, output, resource, signal } from '@angular/core';
import { FormField, form, submit } from '@angular/forms/signals';
import { McpIpcService } from '@mcp/ipc/mcp-ipc.service';
import { McpCreateUserDraft } from '@mcp/models/mcp-create-user-draft';
import { READ_ONLY_USER_NAME, mcpCreateUserSchema } from '@mcp/users/mcp-create-user-schema';
import { ButtonComponent } from '@shared/button/button.component';
import { KeepFocusDirective } from '@shared/button/keep-focus.directive';
import { FieldErrorComponent } from '@shared/field-error/field-error.component';
import { TextFieldComponent } from '@shared/text-field/text-field.component';

/**
 * Creates a database login for agents that can only read, run by Oxbow with the connection's own login. Oxbow
 * generates its password and keeps it in the keychain, so it never appears here, in the history or in a query.
 */
@Component({
  selector: 'app-mcp-create-user-form',
  imports: [
    ButtonComponent,
    KeepFocusDirective,
    FieldErrorComponent,
    FormField,
    TextFieldComponent,
  ],
  templateUrl: './mcp-create-user-form.component.html',
  styleUrl: './mcp-create-user-form.component.css',
})
export class McpCreateUserFormComponent {
  private readonly ipc = inject(McpIpcService);

  /** For unique field ids and labels, and for the preview. */
  readonly connectionId = input.required<string>();
  readonly connectionName = input.required<string>();
  /** Disables Create while the parent creates the user. */
  readonly busy = input(false);

  readonly created = output<string>();
  readonly cancelled = output<void>();

  private readonly draft = signal<McpCreateUserDraft>({ user: 'oxbow_agent' });
  private readonly form = form(this.draft, mcpCreateUserSchema);
  private readonly showingSql = signal(false);

  /** Read with the connection's own login, so it connects; only while shown and for a valid name. */
  private readonly preview = resource({
    params: () => {
      const user = this.draft().user.trim();
      return this.showingSql() && READ_ONLY_USER_NAME.test(user)
        ? { connectionId: this.connectionId(), user }
        : undefined;
    },
    loader: ({ params }) => this.ipc.previewReadOnlyUser(params.connectionId, params.user),
  });

  private toggleSql(): void {
    this.showingSql.update((showing) => !showing);
  }

  private async create(event: Event): Promise<void> {
    event.preventDefault();
    await submit(this.form, async () => {
      this.created.emit(this.draft().user.trim());
      return undefined;
    });
  }
}
