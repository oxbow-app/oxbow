import { Component, computed, inject, input, linkedSignal, output, resource } from '@angular/core';
import { FormField, form, submit } from '@angular/forms/signals';
import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';
import { UserChange } from '@server-admin/ipc/admin-changes';
import { AdminOptions } from '@server-admin/ipc/admin-options';
import { ScopeKind } from '@server-admin/ipc/grant-scope';
import { UserRef } from '@server-admin/ipc/server-user';
import { SCOPE_KIND_LABELS } from '@server-admin/scope-kind-labels';
import { SqlPreviewComponent } from '@server-admin/sql-preview/sql-preview.component';
import { grantSchema } from '@server-admin/user-changes/grant-schema';
import { USER_CHANGES } from '@server-admin/change-runners';
import { injectAdminChange } from '@server-admin/inject-admin-change';
import { GrantDraft } from '@server-admin/user-changes/models/user-change-drafts';
import { toGrantScope } from '@server-admin/user-changes/to-grant-scope';
import { ButtonComponent } from '@shared/button/button.component';
import { KeepFocusDirective } from '@shared/button/keep-focus.directive';
import { FieldErrorComponent } from '@shared/field-error/field-error.component';
import { PopupButtonComponent } from '@shared/popup-button/popup-button.component';
import { SheetComponent } from '@shared/sheet/sheet.component';
import { TextFieldComponent } from '@shared/text-field/text-field.component';

/**
 * Grant…: privileges for `user` on the server, a database, a schema, a table, every table of a schema, or the
 * tables a role creates later, as the engine has them. Databases, schemas and tables come from the tab's
 * session; the SQL shows before it runs.
 */
@Component({
  selector: 'app-grant-sheet',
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
  templateUrl: './grant-sheet.component.html',
  styleUrl: '../../admin-sheet.css',
})
export class GrantSheetComponent {
  private readonly sessions = inject(SessionsIpcService);

  readonly sessionId = input.required<string>();
  readonly user = input.required<UserRef>();
  readonly options = input.required<AdminOptions>();
  /** The login the connection uses, the usual owner of tables created later. */
  readonly login = input('');
  readonly granted = output<void>();
  readonly cancelled = output<void>();

  private readonly labels = SCOPE_KIND_LABELS;
  private readonly heading = computed(() => `Grant Privileges to “${this.user().name}”`);
  private readonly databases = resource({
    params: () => this.sessionId(),
    loader: ({ params }) => this.sessions.listDatabases(params),
  });
  private readonly tree = resource({
    params: () => this.sessionId(),
    loader: ({ params }) => this.sessions.loadSchema(params),
  });
  private readonly databaseNames = computed(() =>
    this.databases.hasValue() ? this.databases.value().map((database) => database.name) : [],
  );
  private readonly schemaNames = computed(() =>
    this.tree.hasValue() ? this.tree.value().schemas.map((schema) => schema.name) : [],
  );

  private readonly draft = linkedSignal<GrantDraft>(() => ({
    scope: this.options().scopes[0]?.scope ?? 'database',
    database: '',
    schema: '',
    table: '',
    owner: this.login(),
    privileges: [],
  }));
  private readonly form = form(this.draft, grantSchema);

  private readonly offered = computed(
    () =>
      this.options().scopes.find((scope) => scope.scope === this.draft().scope)?.privileges ?? [],
  );
  /** The offered privileges, each with whether it is chosen. */
  private readonly choices = computed(() =>
    this.offered().map((name) => ({ name, chosen: this.draft().privileges.includes(name) })),
  );
  private readonly tableNames = computed(() => {
    const schema = this.tree.hasValue()
      ? this.tree.value().schemas.find((node) => node.name === this.draft().schema)
      : undefined;
    return schema?.tables.map((table) => table.name) ?? [];
  });
  private readonly change = computed<UserChange | undefined>(() =>
    this.form().valid()
      ? {
          kind: 'grant',
          user: this.user(),
          scope: toGrantScope(this.draft()),
          privileges: this.draft().privileges,
        }
      : undefined,
  );
  private readonly state = injectAdminChange(this.sessionId, this.change, USER_CHANGES);

  /** A new kind of scope offers other privileges, so the chosen ones are cleared. */
  private chooseScope(event: Event): void {
    const scope = (event.target as HTMLSelectElement).value as ScopeKind;
    this.draft.update((draft) => ({ ...draft, scope, privileges: [] }));
  }

  private togglePrivilege(privilege: string): void {
    this.draft.update((draft) => ({
      ...draft,
      privileges: draft.privileges.includes(privilege)
        ? draft.privileges.filter((chosen) => chosen !== privilege)
        : [...draft.privileges, privilege],
    }));
    this.form.privileges().markAsTouched();
  }

  private async grant(event: Event): Promise<void> {
    event.preventDefault();
    await submit(this.form, async () => {
      if (await this.state.apply()) {
        this.granted.emit();
      }
      return undefined;
    });
  }
}
