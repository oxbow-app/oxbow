import { Component, computed, input, output } from '@angular/core';
import { UserChange } from '@server-admin/ipc/admin-changes';
import { UserGrant } from '@server-admin/ipc/grant-scope';
import { UserRef } from '@server-admin/ipc/server-user';
import { SqlPreviewComponent } from '@server-admin/sql-preview/sql-preview.component';
import { USER_CHANGES } from '@server-admin/change-runners';
import { injectAdminChange } from '@server-admin/inject-admin-change';
import { scopeLabel } from '@server-admin/users/scope-label';
import { ButtonComponent } from '@shared/button/button.component';
import { SheetComponent } from '@shared/sheet/sheet.component';

/** Revoke…: takes back every privilege `user` holds on one scope, after showing the SQL. */
@Component({
  selector: 'app-revoke-sheet',
  imports: [ButtonComponent, SheetComponent, SqlPreviewComponent],
  template: `
    <ox-sheet [heading]="heading()" (dismissed)="cancelled.emit()">
      <div class="form">
        <p class="hint">{{ summary() }}</p>
        <app-sql-preview
          [statements]="state.statements()"
          [loading]="state.previewLoading()"
          [error]="state.previewError()"
        />
        @if (state.applyError(); as error) {
          <p class="error" role="alert">{{ error }}</p>
        }
        <div sheetActions>
          <button oxButton [disabled]="state.busy()" (click)="cancelled.emit()">Cancel</button>
          <button oxButton variant="destructive" [disabled]="state.busy()" (click)="revoke()">
            Revoke
          </button>
        </div>
      </div>
    </ox-sheet>
  `,
  styleUrl: '../../admin-sheet.css',
})
export class RevokeSheetComponent {
  readonly sessionId = input.required<string>();
  readonly user = input.required<UserRef>();
  readonly grant = input.required<UserGrant>();
  readonly revoked = output<void>();
  readonly cancelled = output<void>();

  private readonly heading = computed(() => `Revoke Privileges of “${this.user().name}”?`);
  private readonly summary = computed(
    () =>
      `${scopeLabel(this.grant().scope)}: ${this.user().name} loses ${this.grant().privileges.join(', ')}.`,
  );
  private readonly change = computed<UserChange>(() => ({
    kind: 'revoke',
    user: this.user(),
    scope: this.grant().scope,
    privileges: this.grant().privileges,
  }));
  private readonly state = injectAdminChange(this.sessionId, this.change, USER_CHANGES);

  private async revoke(): Promise<void> {
    if (await this.state.apply()) {
      this.revoked.emit();
    }
  }
}
