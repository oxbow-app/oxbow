import { Component, computed, inject, input, linkedSignal, resource, signal } from '@angular/core';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { DialogIpcService } from '@core/ipc/app/dialog-ipc.service';
import { HomeFolderIpcService } from '@core/ipc/app/home-folder-ipc.service';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';
import { backupCreatedText, backupFileName } from '@backup/backup-file-name';
import { BackupSheetsService } from '@backup/backup-sheets.service';
import { formatFileSize } from '@backup/format-file-size';
import { BackupIpcService } from '@backup/ipc/backup-ipc.service';
import { BackupRun } from '@backup/models/backup-run';
import { RESTORE_CLIENTS } from '@backup/restore-clients';
import { ButtonComponent } from '@shared/button/button.component';
import { ENGINE_TRAITS } from '@shared/engines/engine-traits';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { fileName } from '@shared/files/file-name';
import { homeRelativePath } from '@shared/files/home-relative-path';
import { PopupButtonComponent } from '@shared/popup-button/popup-button.component';
import { ProgressBarComponent } from '@shared/progress-bar/progress-bar.component';
import { SheetComponent } from '@shared/sheet/sheet.component';

/**
 * The Back Up… sheet: which database (and, where a database holds schemas, which schema) and the folder, by
 * default `Documents/Oxbow Backups/<connection>`. The backup reads one consistent moment on a connection of
 * its own and writes a gzip SQL file named by date and time; while it runs the sheet shows the table being
 * read and Stop, which leaves no file. When done it says what it wrote and lists what it left out.
 */
@Component({
  selector: 'app-backup-sheet',
  imports: [
    SheetComponent,
    ButtonComponent,
    ErrorMessageComponent,
    PopupButtonComponent,
    ProgressBarComponent,
  ],
  templateUrl: './backup-sheet.component.html',
  styleUrl: './backup-sheet.component.css',
})
export class BackupSheetComponent {
  private readonly ipc = inject(BackupIpcService);
  private readonly sessions = inject(SessionsIpcService);
  private readonly dialogs = inject(DialogIpcService);
  private readonly homeFolders = inject(HomeFolderIpcService);
  private readonly sheets = inject(BackupSheetsService);

  readonly sessionId = input.required<string>();
  readonly engine = input.required<EngineKind>();

  private readonly traits = computed(() => ENGINE_TRAITS[this.engine()]);
  private readonly restoreClient = computed(() => RESTORE_CLIENTS[this.engine()]);

  private readonly databaseList = resource({
    params: () => this.sessionId(),
    loader: ({ params }) => this.sessions.listDatabases(params),
  });
  /** The databases worth backing up: the server's own maintenance ones are left out, unless connected to one. */
  private readonly databases = computed(() =>
    (this.databaseList.hasValue() ? this.databaseList.value() : []).filter(
      (database) => !database.isSystem || database.isCurrent,
    ),
  );
  private readonly currentDatabase = computed(
    () => this.databases().find((database) => database.isCurrent)?.name ?? null,
  );
  private readonly database = linkedSignal(() => this.currentDatabase());
  /** The database as the backend takes it: null for the session's own. */
  private readonly otherDatabase = computed(() => {
    const database = this.database();
    return database === this.currentDatabase() ? null : database;
  });

  private readonly schemaList = resource({
    params: () =>
      this.traits().schemasInDatabase
        ? { sessionId: this.sessionId(), database: this.otherDatabase() }
        : undefined,
    loader: ({ params }) => this.ipc.schemas(params.sessionId, params.database),
  });
  private readonly schemas = computed(() =>
    this.schemaList.hasValue() ? (this.schemaList.value() ?? []) : [],
  );
  /** One schema to back up on its own; null for the whole database. A new database starts again from all. */
  private readonly schema = linkedSignal<string | null, string | null>({
    source: this.database,
    computation: () => null,
  });

  private readonly defaultFolder = resource({
    params: () => this.sessionId(),
    loader: ({ params }) => this.ipc.defaultFolder(params),
  });
  private readonly folder = linkedSignal(() =>
    this.defaultFolder.hasValue() ? this.defaultFolder.value() : null,
  );
  private readonly home = resource({ loader: () => this.homeFolders.homeFolder() });
  /** The folder as the field shows it, with the home folder as `~`; its tooltip has the full path. */
  private readonly folderLabel = computed(() => {
    const folder = this.folder();
    if (folder === null) {
      return '';
    }
    return homeRelativePath(folder, this.home.hasValue() ? this.home.value() : null);
  });
  private readonly folderError = computed(() => {
    // `resource` wraps a rejection that is not an `Error` and keeps it as `cause`.
    const error = this.defaultFolder.error();
    return error === undefined ? null : describeIpcError(toIpcError(error.cause ?? error));
  });

  private readonly run = signal<BackupRun>({ kind: 'idle' });
  private readonly running = computed(() => this.run().kind === 'running');
  private readonly stopping = computed(() => {
    const run = this.run();
    return run.kind === 'running' && run.stopping;
  });
  private readonly canBackUp = computed(
    () => this.folder() !== null && this.database() !== null && !this.running(),
  );
  private readonly progressText = computed(() => {
    const run = this.run();
    if (run.kind !== 'running') {
      return '';
    }
    if (run.stopping) {
      return 'Stopping…';
    }
    const progress = run.progress;
    if (progress === null) {
      return 'Starting…';
    }
    const rows = progress.rows.toLocaleString('en-US');
    return `Table ${progress.tablesDone + 1} of ${progress.tableCount}, ${progress.table} · ${rows} rows`;
  });
  /** How far, from 0 to 1, by tables finished; null while unknown. */
  private readonly progressValue = computed(() => {
    const run = this.run();
    if (run.kind !== 'running' || run.progress === null || run.progress.tableCount === 0) {
      return null;
    }
    return run.progress.tablesDone / run.progress.tableCount;
  });
  private readonly runError = computed(() => {
    const run = this.run();
    return run.kind === 'failed' ? describeIpcError(run.error) : null;
  });
  private readonly summary = computed(() => {
    const run = this.run();
    return run.kind === 'done' ? run.summary : null;
  });
  private readonly doneText = computed(() => {
    const summary = this.summary();
    if (summary === null) {
      return '';
    }
    const tables = `${summary.tables.toLocaleString('en-US')} ${summary.tables === 1 ? 'table' : 'tables'}`;
    const rows = `${summary.rows.toLocaleString('en-US')} ${summary.rows === 1 ? 'row' : 'rows'}`;
    return `Backed up ${tables} and ${rows} of ${summary.database} to ${fileName(summary.path)} (${formatFileSize(summary.sizeBytes)}).`;
  });

  private setDatabase(event: Event): void {
    this.database.set((event.target as HTMLSelectElement).value);
  }

  private setSchema(event: Event): void {
    const value = (event.target as HTMLSelectElement).value;
    this.schema.set(value === '' ? null : value);
  }

  private async chooseFolder(): Promise<void> {
    const folder = await this.dialogs
      .openFolder('Choose where to save the backup')
      .catch(() => null);
    if (folder !== null) {
      this.folder.set(folder);
    }
  }

  private async backUp(): Promise<void> {
    const folder = this.folder();
    if (folder === null || !this.canBackUp()) {
      return;
    }
    const jobId = crypto.randomUUID();
    const now = new Date();
    this.run.set({ kind: 'running', jobId, progress: null, stopping: false });
    try {
      const summary = await this.ipc.backup(
        {
          sessionId: this.sessionId(),
          jobId,
          database: this.otherDatabase(),
          schema: this.schema(),
          folder,
          fileName: backupFileName(now),
          created: backupCreatedText(now),
        },
        (progress) =>
          this.run.update((run) => (run.kind === 'running' ? { ...run, progress } : run)),
      );
      this.run.set({ kind: 'done', summary });
    } catch (error) {
      this.run.set({ kind: 'failed', error: toIpcError(error) });
    }
  }

  private stop(): void {
    const run = this.run();
    if (run.kind !== 'running') {
      return;
    }
    this.run.set({ ...run, stopping: true });
    void this.ipc.stop(run.jobId).catch(() => undefined);
  }

  private reveal(path: string): void {
    void this.ipc.reveal(path).catch(() => undefined);
  }

  /** Esc and Cancel: while the backup runs, Esc does nothing; Stop is the way out. */
  private dismiss(): void {
    if (!this.running()) {
      this.sheets.close();
    }
  }
}
