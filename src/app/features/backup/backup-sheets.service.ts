import { Service, inject, signal } from '@angular/core';
import { DialogIpcService } from '@core/ipc/app/dialog-ipc.service';
import { BACKUP_FILE_FILTERS } from '@backup/ipc/backup-file-filters';
import { BackupSheetKind } from '@backup/models/backup-sheet-kind';
import { SchemaChangesService } from '@session/schema-changes.service';
import { SessionStateService } from '@session/session-state.service';

/**
 * Opens the Back Up… and Restore… sheets of the window's connection (the window root shows the one in
 * `showing`). Each sheet runs its job on a connection of its own, so the window stays usable around it.
 * After a restore it shows the new structure: the sidebar and the autocompletion of the window's database,
 * or the restored database itself when the user moves there.
 */
@Service()
export class BackupSheetsService {
  private readonly dialogs = inject(DialogIpcService);
  private readonly changes = inject(SchemaChangesService);
  private readonly sessionState = inject(SessionStateService);

  private readonly current = signal<BackupSheetKind | null>(null);

  /** The sheet to show; null when none is open. */
  readonly showing = this.current.asReadonly();

  showBackup(): void {
    this.current.set('backup');
  }

  showRestore(): void {
    this.current.set('restore');
  }

  /** The open panel for a script to restore; null when the user cancels or it fails. */
  chooseFile(): Promise<string | null> {
    return this.dialogs.openFile(BACKUP_FILE_FILTERS).catch(() => null);
  }

  /** A restore into the window's own database finished: what shows its structure loads it again. */
  restoredHere(): void {
    this.changes.notify();
  }

  /** Moves the window to the database a restore created, and closes the sheet once it did. */
  async openDatabase(database: string): Promise<void> {
    if (await this.sessionState.switchDatabase(database)) {
      this.close();
    }
  }

  close(): void {
    this.current.set(null);
  }
}
