import { Component, computed, inject, linkedSignal, resource, signal } from '@angular/core';
import { Listbox, Option } from '@angular/aria/listbox';
import { LucideRefreshCw } from '@lucide/angular';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { UserGrant } from '@server-admin/ipc/grant-scope';
import { ServerAdminIpcService } from '@server-admin/ipc/server-admin-ipc.service';
import { ServerUser, UserRef } from '@server-admin/ipc/server-user';
import { injectAdminSession } from '@server-admin/inject-admin-session';
import { GrantSheetComponent } from '@server-admin/user-changes/grant-sheet/grant-sheet.component';
import { NewUserSheetComponent } from '@server-admin/user-changes/new-user-sheet/new-user-sheet.component';
import { PasswordSheetComponent } from '@server-admin/user-changes/password-sheet/password-sheet.component';
import { RevokeSheetComponent } from '@server-admin/user-changes/revoke-sheet/revoke-sheet.component';
import { ScopeLabelPipe } from '@server-admin/users/scope-label.pipe';
import { userKey } from '@server-admin/users/user-key';
import { SessionStateService } from '@session/session-state.service';
import { ButtonComponent } from '@shared/button/button.component';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';

/** Which sheet the tab shows. */
type UsersSheet = 'newUser' | 'password' | 'grant';

/**
 * The Users tab: the server's users (PostgreSQL roles) and, for the selected one, its privileges by database,
 * schema and table. New User…, Change Password…, Grant… and Revoke… each show their SQL before applying it. It
 * reads on a session of its own. On a read-only connection the users and privileges are there to read only.
 */
@Component({
  selector: 'app-users-tab',
  imports: [
    ButtonComponent,
    ErrorMessageComponent,
    GrantSheetComponent,
    IconButtonComponent,
    Listbox,
    LucideRefreshCw,
    NewUserSheetComponent,
    Option,
    PasswordSheetComponent,
    RevokeSheetComponent,
    ScopeLabelPipe,
  ],
  templateUrl: './users-tab.component.html',
  styleUrl: './users-tab.component.css',
})
export class UsersTabComponent {
  private readonly ipc = inject(ServerAdminIpcService);
  private readonly sessionState = inject(SessionStateService);

  private readonly adminSession = injectAdminSession();
  private readonly readOnly = this.sessionState.readOnly;
  private readonly login = computed(() => this.sessionState.connection()?.user ?? '');

  private readonly options = resource({
    params: () => this.adminSession.value(),
    loader: ({ params: sessionId }) => this.ipc.options(sessionId),
  });
  private readonly users = resource({
    params: () => this.adminSession.value(),
    loader: ({ params: sessionId }) => this.ipc.listUsers(sessionId),
  });
  private readonly items = computed(() =>
    (this.users.hasValue() ? this.users.value() : []).map((user) => ({
      key: userKey(user),
      user,
    })),
  );

  /** The selected user's key: the one picked before while it is still listed, else the first. */
  private readonly selected = linkedSignal<readonly { key: string }[], string[]>({
    source: this.items,
    computation: (items, previous) => {
      const kept = previous?.value.filter((key) => items.some((item) => item.key === key)) ?? [];
      return kept.length > 0 ? kept : items.slice(0, 1).map((item) => item.key);
    },
  });
  private readonly selectedUser = computed<ServerUser | undefined>(() => {
    const [key] = this.selected();
    return this.items().find((item) => item.key === key)?.user;
  });
  private readonly selectedRef = computed<UserRef | undefined>(() => {
    const user = this.selectedUser();
    return user === undefined ? undefined : { name: user.name, host: user.host };
  });

  private readonly grants = resource({
    params: () => {
      const sessionId = this.adminSession.value();
      const user = this.selectedRef();
      return sessionId === undefined || user === undefined ? undefined : { sessionId, user };
    },
    loader: ({ params }) => this.ipc.listGrants(params.sessionId, params.user),
  });

  private readonly loadError = computed(() => {
    const failure = this.users.error() ?? this.adminSession.error() ?? this.options.error();
    return failure ? describeIpcError(toIpcError(failure)) : null;
  });
  private readonly grantsError = computed(() => {
    const failure = this.grants.error();
    return failure ? describeIpcError(toIpcError(failure)) : null;
  });
  /** The selected user's grants, each with its privileges as one line. */
  private readonly grantRows = computed(() =>
    (this.grants.hasValue() ? this.grants.value() : []).map((grant) => ({
      grant,
      privileges: grant.privileges.join(', '),
    })),
  );
  private readonly memberOf = computed(() => this.selectedUser()?.memberOf.join(', ') ?? '');
  private readonly attributes = computed(() => {
    const user = this.selectedUser();
    if (user === undefined) {
      return '';
    }
    const login = user.canLogin === false ? ['Cannot Log In'] : [];
    return [...user.attributes, ...login].join(', ');
  });

  private readonly sheet = signal<UsersSheet | null>(null);
  private readonly revoking = signal<UserGrant | null>(null);

  private refresh(): void {
    this.users.reload();
    this.grants.reload();
  }

  private created(user: UserRef): void {
    this.sheet.set(null);
    this.selected.set([userKey(user)]);
    this.users.reload();
  }

  private changedGrants(): void {
    this.sheet.set(null);
    this.revoking.set(null);
    this.grants.reload();
  }
}
