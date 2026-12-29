import { Component, computed, inject, resource, signal } from '@angular/core';
import { LucideChevronsUpDown } from '@lucide/angular';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { DatabaseInfo } from '@core/ipc/sessions/database-info';
import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';
import { DropDatabaseSheetComponent } from '@server-admin/databases/drop-database-sheet/drop-database-sheet.component';
import { NewDatabaseSheetComponent } from '@server-admin/databases/new-database-sheet/new-database-sheet.component';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { PopupButtonComponent } from '@shared/popup-button/popup-button.component';
import { SessionStateService } from '@session/session-state.service';

/** The sheet the list's New Database… or Drop Database… opened. */
type DatabaseSheet = 'new' | 'drop';

/**
 * The database selector under the connection name: lists the server's databases (the engine's own ones last,
 * in a "System" group) and moves the workspace to the one chosen. The list is read once per session, so a
 * switch reloads it for the new session. A failed switch leaves the workspace where it was and says why. Its
 * last items, New Database… and Drop Database…, open their sheets and leave the selection where it was.
 */
@Component({
  selector: 'app-database-switcher',
  imports: [
    DropDatabaseSheetComponent,
    LucideChevronsUpDown,
    NewDatabaseSheetComponent,
    PopupButtonComponent,
  ],
  templateUrl: './database-switcher.component.html',
  styleUrl: './database-switcher.component.css',
})
export class DatabaseSwitcherComponent {
  private readonly sessionState = inject(SessionStateService);
  private readonly ipc = inject(SessionsIpcService);

  private readonly databases = resource({
    params: () => this.sessionState.sessionId() ?? undefined,
    loader: ({ params: sessionId }) => this.ipc.listDatabases(sessionId),
  });

  private readonly all = computed<DatabaseInfo[]>(
    () => (this.databases.hasValue() ? this.databases.value() : null) ?? [],
  );
  private readonly regular = computed(() => this.all().filter((db) => !db.isSystem));
  private readonly system = computed(() => this.all().filter((db) => db.isSystem));
  private readonly current = computed(() => this.all().find((db) => db.isCurrent)?.name ?? '');
  /**
   * Shown until the list loads (the connection is still opening, or the list is being read): the connection's
   * database, so the picker never shows its first action instead.
   */
  private readonly placeholder = computed(() => this.sessionState.connection()?.database ?? '');

  private readonly switching = signal(false);
  private readonly error = signal<string | null>(null);
  private readonly disabled = computed(() => this.switching() || this.all().length === 0);
  private readonly managing = signal<DatabaseSheet | null>(null);

  private async choose(event: Event): Promise<void> {
    const select = event.target as HTMLSelectElement;
    const action = select.selectedOptions[0]?.dataset['action'];
    if (action === 'new' || action === 'drop') {
      select.value = this.current();
      this.managing.set(action);
      return;
    }
    const name = select.value;
    if (name === this.current()) {
      return;
    }
    this.switching.set(true);
    this.error.set(null);
    try {
      if (!(await this.sessionState.switchDatabase(name))) {
        // Kept the current database (the user cancelled the discard alert).
        select.value = this.current();
      }
    } catch (failure) {
      this.error.set(describeIpcError(toIpcError(failure)).title);
      select.value = this.current();
    } finally {
      this.switching.set(false);
    }
  }

  /** A database was created or dropped: the sheet closes and the list is read again. */
  private changed(): void {
    this.managing.set(null);
    this.databases.reload();
  }
}
