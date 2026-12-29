import { Component, input, linkedSignal, output } from '@angular/core';
import { FormField, form, submit } from '@angular/forms/signals';
import { McpUserDraft } from '@mcp/models/mcp-user-draft';
import { mcpUserSchema } from '@mcp/users/mcp-user-schema';
import { ButtonComponent } from '@shared/button/button.component';
import { KeepFocusDirective } from '@shared/button/keep-focus.directive';
import { FieldErrorComponent } from '@shared/field-error/field-error.component';
import { TextFieldComponent } from '@shared/text-field/text-field.component';

/**
 * Sets the database user the MCP logs in as on one connection, instead of the connection's own user. The password
 * is typed fresh every time (the saved one never comes back from the Keychain) and an empty one means none.
 */
@Component({
  selector: 'app-mcp-user-form',
  imports: [
    ButtonComponent,
    KeepFocusDirective,
    FieldErrorComponent,
    FormField,
    TextFieldComponent,
  ],
  templateUrl: './mcp-user-form.component.html',
  styleUrl: './mcp-user-form.component.css',
})
export class McpUserFormComponent {
  /** For unique field ids and labels. */
  readonly connectionId = input.required<string>();
  readonly connectionName = input.required<string>();
  /** The user set now, to start from when changing it. */
  readonly currentUser = input<string | null>(null);
  /** Disables Save while the parent stores the user. */
  readonly busy = input(false);

  readonly saved = output<McpUserDraft>();
  readonly cancelled = output<void>();

  private readonly draft = linkedSignal<McpUserDraft>(() => ({
    user: this.currentUser() ?? '',
    password: '',
  }));
  private readonly form = form(this.draft, mcpUserSchema);

  private async save(event: Event): Promise<void> {
    event.preventDefault();
    await submit(this.form, async () => {
      const { user, password } = this.draft();
      this.saved.emit({ user: user.trim(), password });
      return undefined;
    });
  }
}
