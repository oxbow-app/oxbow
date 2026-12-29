import { Component, computed, inject, input, linkedSignal, resource, signal } from '@angular/core';
import { FormField, form, submit } from '@angular/forms/signals';
import { ConnectionConfig } from '@connections/ipc/connection-config';
import { IpcError } from '@core/ipc/errors/ipc-error';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';
import { BackupListComponent } from '@backup/backup-list/backup-list.component';
import { BackupSheetsService } from '@backup/backup-sheets.service';
import { formatFileSize } from '@backup/format-file-size';
import { BackupIpcService } from '@backup/ipc/backup-ipc.service';
import { RestoreDestination, RestoreDraft } from '@backup/models/restore-draft';
import { RestoreRun } from '@backup/models/restore-run';
import { McpAccessService } from '@mcp/mcp-access.service';
import { ButtonComponent } from '@shared/button/button.component';
import { KeepFocusDirective } from '@shared/button/keep-focus.directive';
import { ENGINE_LABELS } from '@shared/engines/engine-labels';
import { ENGINE_TRAITS } from '@shared/engines/engine-traits';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { FieldErrorComponent } from '@shared/field-error/field-error.component';
import { fileName } from '@shared/files/file-name';
import { ProgressBarComponent } from '@shared/progress-bar/progress-bar.component';
import { Segment } from '@shared/segmented-control/models/segment';
import { SegmentedControlComponent } from '@shared/segmented-control/segmented-control.component';
import { SheetComponent } from '@shared/sheet/sheet.component';
import { TextFieldComponent } from '@shared/text-field/text-field.component';
import { restoreSchema } from './restore-schema';
import { toBackupChoices } from './to-backup-choices';

const DESTINATIONS: readonly Segment<RestoreDestination>[] = [
  { value: 'new', label: 'New Database' },
  { value: 'current', label: 'This Database' },
];

/**
 * The Restore… sheet: one of the backups Oxbow remembers of this connection, or any `.sql` or `.sql.gz` file,
 * run into a new database or into the window's own, which must be empty. Where the engine can undo schema
 * changes the restore is one transaction; elsewhere the sheet says up front that a failure keeps what ran,
 * and after one lists it. A protected connection asks for the database's name; a read-only one restores
 * nothing and says why.
 */
@Component({
  selector: 'app-restore-sheet',
  imports: [
    SheetComponent,
    BackupListComponent,
    ButtonComponent,
    KeepFocusDirective,
    ErrorMessageComponent,
    FieldErrorComponent,
    FormField,
    ProgressBarComponent,
    SegmentedControlComponent,
    TextFieldComponent,
  ],
  templateUrl: './restore-sheet.component.html',
  styleUrl: './restore-sheet.component.css',
})
export class RestoreSheetComponent {
  private readonly ipc = inject(BackupIpcService);
  private readonly sessions = inject(SessionsIpcService);
  private readonly sheets = inject(BackupSheetsService);
  private readonly access = inject(McpAccessService);

  readonly sessionId = input.required<string>();
  readonly connection = input.required<ConnectionConfig>();

  private readonly destinations = DESTINATIONS;
  private readonly traits = computed(() => ENGINE_TRAITS[this.connection().engine]);
  private readonly readOnlyError = computed(() =>
    this.connection().readOnly ? describeIpcError({ kind: 'restoreIntoReadOnly' }) : null,
  );
  /** Said before the restore starts on an engine whose schema changes commit on their own. */
  private readonly partialNote = computed(() =>
    this.traits().transactionalDdl
      ? null
      : `${ENGINE_LABELS[this.connection().engine]} can’t undo schema changes: if the restore fails, what ran before it stays in the database, and Oxbow lists it.`,
  );

  private readonly backups = resource({
    params: () => this.sessionId(),
    loader: ({ params }) => this.ipc.list(params),
  });
  private readonly listError = computed(() => {
    // `resource` wraps a rejection that is not an `Error` and keeps it as `cause`.
    const error = this.backups.error();
    return error === undefined ? null : describeIpcError(toIpcError(error.cause ?? error));
  });
  /** Files chosen with Choose File…, newest first. */
  private readonly picked = signal<readonly string[]>([]);
  private readonly choices = computed(() =>
    toBackupChoices(this.backups.hasValue() ? this.backups.value() : [], this.picked()),
  );
  private readonly path = linkedSignal<string | null>(() => this.choices()[0]?.path ?? null);
  /** The database the chosen backup was made of, when Oxbow remembers it. */
  private readonly sourceDatabase = computed(() => {
    const records = this.backups.hasValue() ? this.backups.value() : [];
    return records.find((record) => record.path === this.path())?.database ?? null;
  });

  private readonly databaseList = resource({
    params: () => this.sessionId(),
    loader: ({ params }) => this.sessions.listDatabases(params),
  });
  private readonly databaseNames = computed(() =>
    (this.databaseList.hasValue() ? this.databaseList.value() : []).map(
      (database) => database.name,
    ),
  );
  /** The window's database by name; a SQLite database is its file. */
  private readonly currentName = computed(() => {
    if (this.traits().fileBased) {
      return fileName(this.connection().database ?? '');
    }
    const databases = this.databaseList.hasValue() ? this.databaseList.value() : [];
    return databases.find((database) => database.isCurrent)?.name ?? '';
  });

  private readonly draft = linkedSignal<string, RestoreDraft>({
    // A new backup suggests a new name; the rest of the form stays as it was.
    source: () => `${this.sourceDatabase() ?? this.currentName()}_restored`,
    computation: (suggested, previous) => ({
      destination:
        previous?.value.destination ?? (this.traits().createsDatabases ? 'new' : 'current'),
      newDatabase: suggested,
      confirmation: previous?.value.confirmation ?? '',
    }),
  });
  private readonly target = computed(() =>
    this.draft().destination === 'new' ? this.draft().newDatabase.trim() : this.currentName(),
  );
  /** Set when the backend asked for the name although the status did not say protected (yet). */
  private readonly confirmationAsked = signal(false);
  private readonly confirms = computed(
    () => this.access.rowOf(this.connection().id)?.protected === true || this.confirmationAsked(),
  );
  private readonly form = form(
    this.draft,
    restoreSchema({
      taken: this.databaseNames,
      confirms: this.confirms,
      target: this.target,
      running: () => this.running(),
    }),
  );

  private readonly run = signal<RestoreRun>({ kind: 'idle' });
  private readonly running = computed(() => this.run().kind === 'running');
  private readonly stopping = computed(() => {
    const run = this.run();
    return run.kind === 'running' && run.stopping;
  });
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
    const statements = progress.statements.toLocaleString('en-US');
    return `${statements} statements · ${formatFileSize(progress.bytesRead)} of ${formatFileSize(progress.bytesTotal)}`;
  });
  private readonly progressValue = computed(() => {
    const run = this.run();
    if (run.kind !== 'running' || run.progress === null || run.progress.bytesTotal === 0) {
      return null;
    }
    return run.progress.bytesRead / run.progress.bytesTotal;
  });
  private readonly failure = computed(() => {
    const run = this.run();
    return run.kind === 'failed' ? run.error : null;
  });
  private readonly runError = computed(() => {
    const error = this.failure();
    return error === null ? null : describeIpcError(error);
  });
  /** What a restore that did not finish had already run and kept, in order. */
  private readonly applied = computed(() => keptStatements(this.failure()));
  private readonly summary = computed(() => {
    const run = this.run();
    return run.kind === 'done' ? run.summary : null;
  });
  private readonly doneText = computed(() => {
    const summary = this.summary();
    if (summary === null) {
      return '';
    }
    const count = summary.statements.toLocaleString('en-US');
    return `Restored ${summary.database}: ${count} ${summary.statements === 1 ? 'statement' : 'statements'} ran.`;
  });
  /** Whether the restored database is another one the window can move to. */
  private readonly canOpen = computed(
    () =>
      this.summary() !== null &&
      this.draft().destination === 'new' &&
      this.traits().switchesDatabase,
  );

  private async chooseFile(): Promise<void> {
    const path = await this.sheets.chooseFile();
    if (path === null) {
      return;
    }
    this.picked.update((picked) => [path, ...picked.filter((other) => other !== path)]);
    this.path.set(path);
  }

  private async restore(event: Event): Promise<void> {
    event.preventDefault();
    const path = this.path();
    if (path === null || this.running()) {
      return;
    }
    await submit(this.form, async () => {
      await this.start(path);
      return undefined;
    });
  }

  private async start(path: string): Promise<void> {
    const { destination, confirmation } = this.draft();
    const intoNew = destination === 'new';
    const jobId = crypto.randomUUID();
    this.run.set({ kind: 'running', jobId, progress: null, stopping: false });
    try {
      const summary = await this.ipc.restore(
        {
          sessionId: this.sessionId(),
          jobId,
          path,
          database: intoNew ? this.target() : null,
          createDatabase: intoNew,
          confirmation: this.confirms() ? confirmation : null,
        },
        (progress) =>
          this.run.update((run) => (run.kind === 'running' ? { ...run, progress } : run)),
      );
      this.run.set({ kind: 'done', summary });
      if (!intoNew) {
        this.sheets.restoredHere();
      }
    } catch (rejection) {
      const error = toIpcError(rejection);
      if (error.kind === 'restoreNotConfirmed') {
        this.confirmationAsked.set(true);
      }
      this.run.set({ kind: 'failed', error });
      if (!intoNew) {
        // A restore that kept part of what it ran changed the window's database.
        this.sheets.restoredHere();
      }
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

  private open(database: string): void {
    void this.sheets.openDatabase(database).catch(() => undefined);
  }

  /** Esc and Cancel: while the restore runs, Esc does nothing; Stop is the way out. */
  private dismiss(): void {
    if (!this.running()) {
      this.sheets.close();
    }
  }
}

/** The statements a failed or stopped restore kept; none when it was undone or failed otherwise. */
function keptStatements(error: IpcError | null): readonly string[] {
  if (error === null || (error.kind !== 'restoreFailed' && error.kind !== 'restoreStopped')) {
    return [];
  }
  return error.rolledBack ? [] : error.applied;
}
