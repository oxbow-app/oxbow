import { Service, computed, inject } from '@angular/core';
import { BackupSheetsService } from '@backup/backup-sheets.service';
import { LastConnectionService } from '@session/last-connection/last-connection.service';
import { SessionStateService } from '@session/session-state.service';
import { ENGINE_TRAITS } from '@shared/engines/engine-traits';
import { ServerPage } from '@tabs/models/workspace-tab';
import { TabsService } from '@tabs/tabs.service';

/**
 * What can be done with the window's connection: Search Data…, Back Up…, Restore…, its server's Processes and
 * Users, and Disconnect. The menu under the connection's name and the app menu (the menu bar on macOS, ≡ on
 * Windows and Linux) both offer them, so they do the same thing.
 */
@Service()
export class ConnectionActionsService {
  private readonly sessionState = inject(SessionStateService);
  private readonly lastConnection = inject(LastConnectionService);
  private readonly tabs = inject(TabsService);
  private readonly backups = inject(BackupSheetsService);

  /** Whether the connection has server sessions and users to administer (not a file). */
  readonly administersServer = computed(() => {
    const connection = this.sessionState.connection();
    return connection !== null && ENGINE_TRAITS[connection.engine].serverAdmin;
  });

  searchData(): void {
    this.tabs.openDataSearch();
  }

  backUp(): void {
    this.backups.showBackup();
  }

  restore(): void {
    this.backups.showRestore();
  }

  /** Opens the Processes or Users tab; does nothing when the engine has no server to administer. */
  openServer(page: ServerPage): void {
    if (this.administersServer()) {
      this.tabs.openServer(page);
    }
  }

  /** Leaves the connection, asking first about unsaved edits. */
  disconnect(): void {
    void this.lastConnection.disconnect();
  }
}
