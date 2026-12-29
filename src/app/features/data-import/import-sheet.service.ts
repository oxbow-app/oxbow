import { Service, computed, inject, signal } from '@angular/core';
import { DialogIpcService } from '@core/ipc/app/dialog-ipc.service';
import { IMPORT_FILE_FILTERS } from '@data-import/ipc/import-file-filters';
import { ImportTarget } from '@data-import/ipc/import-target';
import { TabsService } from '@tabs/tabs.service';
import { SchemaChangesService } from '@session/schema-changes.service';
import { SessionStateService } from '@session/session-state.service';
import { TableSessionsService } from '@table-tabs/table-sessions.service';
import { ImportRequest } from './models/import-request';

/**
 * Opens the Import Data sheet: the open panel first, then the sheet on the chosen file (the window root
 * shows it while `request` is set). After an import it reloads what shows the table: the sidebar and the
 * autocompletion for a new table, the open tabs of an existing one. A read-only connection imports nothing.
 */
@Service()
export class ImportSheetService {
  private readonly dialogs = inject(DialogIpcService);
  private readonly changes = inject(SchemaChangesService);
  private readonly tabs = inject(TabsService);
  private readonly tableSessions = inject(TableSessionsService);

  private readonly sessionState = inject(SessionStateService);

  private readonly current = signal<ImportRequest | null>(null);

  /** Whether Import Data can run: not on a read-only connection. */
  readonly available = computed(() => !this.sessionState.readOnly());

  /** The sheet to show; null when none is open. */
  readonly request = this.current.asReadonly();

  /**
   * Asks for a file and opens the sheet on it, into `table` or, when null, into a new table of `schema`.
   * Choosing nothing opens nothing.
   */
  async start(
    sessionId: string,
    schema: string,
    table: string | null,
    tables: readonly string[],
  ): Promise<void> {
    if (!this.available()) {
      return;
    }
    const path = await this.chooseFile();
    if (path !== null) {
      this.current.set({ sessionId, path, schema, table, tables });
    }
  }

  /** The open panel, for a first or another file; null when the user cancels or it fails. */
  chooseFile(): Promise<string | null> {
    return this.dialogs.openFile(IMPORT_FILE_FILTERS).catch(() => null);
  }

  /** The rows of `target` are in: shows them wherever the table is on screen. */
  imported(target: ImportTarget): void {
    if (target.kind === 'newTable') {
      this.changes.notify();
      return;
    }
    for (const tab of this.tabs.tabs()) {
      if (
        tab.kind === 'table' &&
        tab.table.schema === target.schema &&
        tab.table.table === target.table
      ) {
        this.tableSessions.get(tab.id)?.refresh();
      }
    }
  }

  close(): void {
    this.current.set(null);
  }
}
