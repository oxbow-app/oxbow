import { Component, computed, inject, input, linkedSignal, resource, signal } from '@angular/core';
import { LucideFile } from '@lucide/angular';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { ImportFormat } from '@data-import/ipc/import-format';
import { ImportIpcService } from '@data-import/ipc/import-ipc.service';
import { ImportOptions } from '@data-import/ipc/import-options';
import { Separator } from '@data-import/ipc/separator';
import { TextEncoding } from '@data-import/ipc/text-encoding';
import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';
import { cellToText } from '@results/cells/format/cell-to-text';
import { ButtonComponent } from '@shared/button/button.component';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { PopupButtonComponent } from '@shared/popup-button/popup-button.component';
import { SegmentedControlComponent } from '@shared/segmented-control/segmented-control.component';
import { Segment } from '@shared/segmented-control/models/segment';
import { SheetComponent } from '@shared/sheet/sheet.component';
import { TextFieldComponent } from '@shared/text-field/text-field.component';
import { buildImportTarget } from '@data-import/build-import-target';
import { ColumnChipComponent } from '@data-import/column-chip/column-chip.component';
import { ChipOption } from '@data-import/column-chip/models/chip-option';
import { describeImportFile } from '@data-import/describe-import-file';
import { describeImportPlan, importButtonLabel } from '@data-import/describe-import-plan';
import { ValueKind } from '@data-import/ipc/import-preview';
import { ImportSheetService } from '@data-import/import-sheet.service';
import { matchColumns } from '@data-import/match-columns';
import { ImportColumnHeader } from '@data-import/models/import-column-header';
import {
  ColumnMappingChoice,
  ImportDestination,
  ImportTargetDraft,
  NewColumnDraft,
} from '@data-import/models/import-target-draft';
import { ImportRequest } from '@data-import/models/import-request';
import { ImportRun } from '@data-import/models/import-run';
import { sqlName } from '@data-import/sql-name';
import { tableNameFromPath } from '@data-import/table-name-from-path';

/** How many preview rows the sheet shows; the backend sends more. */
const SHOWN_ROWS = 8;

const DESTINATIONS: readonly Segment<ImportDestination>[] = [
  { value: 'new', label: 'New Table' },
  { value: 'existing', label: 'Existing Table' },
];

/** File columns of these kinds hold numbers, drawn in the number color. */
const NUMBER_KINDS: ReadonlySet<ValueKind> = new Set(['integer', 'bigInteger', 'decimal', 'float']);

const NOT_IMPORTED: ChipOption = { value: '', label: 'Don’t Import' };

const FORMAT_NAMES: Readonly<Record<ImportFormat, string>> = {
  csv: 'CSV',
  tsv: 'TSV',
  excel: 'Excel',
  json: 'JSON',
};

const SEPARATOR_NAMES: Readonly<Record<Separator, string>> = {
  comma: 'Comma',
  semicolon: 'Semicolon',
  tab: 'Tab',
  pipe: 'Vertical Bar',
};

const ENCODING_NAMES: Readonly<Record<TextEncoding, string>> = {
  utf8: 'UTF-8',
  utf16: 'UTF-16',
  windows1252: 'Windows-1252',
};

/**
 * The Import Data sheet, top to bottom: the chosen file and what was found in it; how to read it (format,
 * separator, sheet, encoding, header, empty values); where the rows go, a new table (its name and primary key)
 * or an existing one; and one table of the file's columns, each header saying what the column becomes (its
 * name and type in the new table, or the table column it feeds) above the first rows. The footer says how
 * many rows go where. Import runs everything in one transaction; while it runs the sheet shows the rows
 * inserted so far and Stop, and when it fails nothing was kept and the error names the row.
 */
@Component({
  selector: 'app-import-sheet',
  imports: [
    SheetComponent,
    ButtonComponent,
    ColumnChipComponent,
    ErrorMessageComponent,
    LucideFile,
    PopupButtonComponent,
    SegmentedControlComponent,
    TextFieldComponent,
  ],
  templateUrl: './import-sheet.component.html',
  styleUrl: './import-sheet.component.css',
})
export class ImportSheetComponent {
  private readonly ipc = inject(ImportIpcService);
  private readonly sessions = inject(SessionsIpcService);
  private readonly launcher = inject(ImportSheetService);

  readonly request = input.required<ImportRequest>();

  private readonly destinations = DESTINATIONS;
  private readonly formats = Object.entries(FORMAT_NAMES) as [ImportFormat, string][];
  private readonly separators = Object.entries(SEPARATOR_NAMES) as [Separator, string][];
  private readonly encodings = Object.entries(ENCODING_NAMES) as [TextEncoding, string][];

  private readonly path = linkedSignal(() => this.request().path);
  private readonly fileName = computed(() => this.path().split(/[\\/]/).pop() ?? this.path());

  // How to read the file. A new file starts again from what its extension says.
  private readonly format = linkedSignal<string, ImportFormat | null>({
    source: this.path,
    computation: () => null,
  });
  private readonly separator = linkedSignal<string, Separator | null>({
    source: this.path,
    computation: () => null,
  });
  private readonly encoding = linkedSignal<string, TextEncoding | null>({
    source: this.path,
    computation: () => null,
  });
  private readonly sheet = linkedSignal<string, string | null>({
    source: this.path,
    computation: () => null,
  });
  private readonly headerRow = signal(true);
  private readonly emptyAsNull = signal(true);

  private readonly options = computed<ImportOptions>(() => ({
    format: this.format(),
    separator: this.separator(),
    encoding: this.encoding(),
    headerRow: this.headerRow(),
    sheet: this.sheet(),
    emptyAsNull: this.emptyAsNull(),
  }));

  private readonly preview = resource({
    params: () => ({
      sessionId: this.request().sessionId,
      path: this.path(),
      options: this.options(),
    }),
    loader: ({ params }) => this.ipc.preview(params.sessionId, params.path, params.options),
  });
  private readonly loaded = computed(() =>
    this.preview.hasValue() ? this.preview.value() : undefined,
  );
  /** `resource` wraps a rejection that is not an `Error` and keeps it as `cause`. */
  private readonly previewError = computed(() => {
    const error = this.preview.error();
    return error === undefined ? null : describeIpcError(toIpcError(error.cause ?? error));
  });
  private readonly columns = computed(() => this.loaded()?.columns ?? []);
  private readonly shownRows = computed(() =>
    // `null` is SQL NULL, drawn as a faint NULL.
    (this.loaded()?.rows ?? []).slice(0, SHOWN_ROWS).map((row) => row.map(cellToText)),
  );
  private readonly readFormat = computed(() => this.loaded()?.format ?? null);
  /** "Automatic", with what it read the file as: "Automatic (CSV)". */
  private readonly automaticFormat = computed(() => {
    const format = this.readFormat();
    return format === null ? 'Automatic' : `Automatic (${FORMAT_NAMES[format]})`;
  });
  private readonly automaticSeparator = computed(() => {
    const separator = this.loaded()?.separator ?? null;
    return separator === null ? 'Automatic' : `Automatic (${SEPARATOR_NAMES[separator]})`;
  });
  private readonly automaticEncoding = computed(() => {
    const encoding = this.loaded()?.encoding ?? null;
    return encoding === null ? 'Automatic' : `Automatic (${ENCODING_NAMES[encoding]})`;
  });
  /** CSV and TSV are text, so they have an encoding. */
  private readonly readsText = computed(() => {
    const format = this.readFormat();
    return format === 'csv' || format === 'tsv';
  });
  /** "3 rows, 4 columns, read as CSV with commas in UTF-8"; empty until the file is read. */
  private readonly fileSummary = computed(() => {
    const preview = this.loaded();
    return preview === undefined ? '' : describeImportFile(preview);
  });
  private readonly caption = computed(() => {
    if (this.destination() === 'existing') {
      return 'Columns: the table column each one goes into, above what it will hold';
    }
    const preview = this.loaded();
    const sampled = preview?.moreRows
      ? `, suggested from the first ${preview.sampledRows.toLocaleString('en-US')} rows`
      : '';
    return `Columns: each one’s name and type in the new table${sampled}, above what it will hold`;
  });

  // Where the rows go.
  private readonly destination = linkedSignal<ImportRequest, ImportDestination>({
    source: this.request,
    computation: (request) => (request.table === null ? 'new' : 'existing'),
  });
  private readonly table = linkedSignal(
    () => this.request().table ?? this.request().tables[0] ?? null,
  );
  private readonly tableColumns = resource({
    params: () => {
      const table = this.table();
      return this.destination() === 'existing' && table !== null
        ? { sessionId: this.request().sessionId, schema: this.request().schema, table }
        : undefined;
    },
    loader: ({ params }) =>
      this.sessions.loadColumns(params.sessionId, params.schema, params.table),
  });
  private readonly targetColumns = computed(() =>
    this.tableColumns.hasValue() ? this.tableColumns.value() : [],
  );
  private readonly mapping = linkedSignal<{ file: string[]; table: string[] }, ColumnMappingChoice>(
    {
      source: () => ({
        file: this.columns().map((column) => column.name),
        table: this.targetColumns().map((column) => column.name),
      }),
      computation: ({ file, table }, previous) => matchColumns(file, table, previous?.value),
    },
  );
  private readonly mappingRows = computed(() =>
    [...this.mapping()].map(([source, target]) => ({ source, target: target ?? '' })),
  );

  private readonly newTableName = linkedSignal(() => tableNameFromPath(this.path()));
  private readonly newColumns = linkedSignal<string[], NewColumnDraft[]>({
    source: () => this.columns().map((column) => `${column.name}\u001f${column.suggestedType}`),
    computation: (_keys, previous) =>
      this.columns().map(
        (column) =>
          previous?.value.find((draft) => draft.source === column.name) ?? {
            source: column.name,
            name: sqlName(column.name),
            dataType: column.suggestedType,
            included: true,
          },
      ),
  });
  private readonly primaryKey = linkedSignal<string[], string | null>({
    source: () => this.columns().map((column) => column.name),
    computation: (names, previous) => {
      const kept = previous?.value;
      if (kept !== undefined && kept !== null && names.includes(kept)) {
        return kept;
      }
      // A first column named id is the key people expect.
      return names.find((name) => name.toLowerCase() === 'id') ?? null;
    },
  });

  private readonly draft = computed<ImportTargetDraft>(() => ({
    destination: this.destination(),
    schema: this.request().schema,
    table: this.table(),
    mapping: this.mapping(),
    newTableName: this.newTableName(),
    newColumns: this.newColumns(),
    primaryKey: this.primaryKey(),
  }));
  private readonly target = computed(() =>
    this.loaded() === undefined ? null : buildImportTarget(this.draft()),
  );

  /** Each file column's header: what it becomes, in the destination picked. */
  private readonly headers = computed<ImportColumnHeader[]>(() => {
    const columns = this.columns();
    if (this.destination() === 'existing') {
      const mapping = this.mapping();
      const options = [
        NOT_IMPORTED,
        ...this.targetColumns().map((column) => ({
          value: column.name,
          label: `${column.name} · ${column.typeName}`,
        })),
      ];
      return columns.map((column) => {
        const target = mapping.get(column.name) ?? null;
        return {
          kind: 'existing',
          source: column.name,
          included: target !== null,
          name: column.name,
          value: target ?? '',
          options,
          number: NUMBER_KINDS.has(column.kind),
        };
      });
    }
    const drafts = this.newColumns();
    const choices = this.loaded()?.typeChoices ?? [];
    return columns.map((column) => {
      const draft = drafts.find((candidate) => candidate.source === column.name);
      const types = [...new Set([column.suggestedType, ...choices])];
      return {
        kind: 'new',
        source: column.name,
        included: draft?.included ?? true,
        name: draft?.name ?? column.name,
        value: draft?.dataType ?? column.suggestedType,
        options: types.map((type) => ({ value: type, label: type })),
        number: NUMBER_KINDS.has(column.kind),
      };
    });
  });

  private readonly run = signal<ImportRun>({ kind: 'idle' });
  private readonly importing = computed(() => this.run().kind === 'importing');
  private readonly canImport = computed(() => this.target() !== null && !this.importing());
  private readonly importLabel = computed(() => importButtonLabel(this.loaded()));
  /** How many rows go where, or what is missing first. */
  private readonly planText = computed(() => {
    const preview = this.loaded();
    return preview === undefined ? '' : describeImportPlan(preview, this.draft());
  });
  private readonly progressText = computed(() => {
    const run = this.run();
    if (run.kind !== 'importing') {
      return '';
    }
    if (run.stopping) {
      return 'Stopping…';
    }
    return run.rows === 0 ? 'Importing…' : `Importing… ${run.rows.toLocaleString('en-US')} rows`;
  });
  private readonly runError = computed(() => {
    const run = this.run();
    return run.kind === 'failed' ? describeIpcError(run.error) : null;
  });
  private readonly doneText = computed(() => {
    const run = this.run();
    if (run.kind !== 'done') {
      return '';
    }
    const rows = run.summary.rowsImported;
    const count = `${rows.toLocaleString('en-US')} ${rows === 1 ? 'row' : 'rows'}`;
    return run.summary.createdTable
      ? `Created ${run.table} with ${count}.`
      : `Imported ${count} into ${run.table}.`;
  });

  private async chooseFile(): Promise<void> {
    const path = await this.launcher.chooseFile();
    if (path !== null) {
      this.path.set(path);
      this.run.set({ kind: 'idle' });
    }
  }

  private setFormat(event: Event): void {
    const value = (event.target as HTMLInputElement | HTMLSelectElement).value;
    this.format.set(this.formats.find(([format]) => format === value)?.[0] ?? null);
    this.sheet.set(null);
  }

  private setSeparator(event: Event): void {
    const value = (event.target as HTMLInputElement | HTMLSelectElement).value;
    this.separator.set(this.separators.find(([separator]) => separator === value)?.[0] ?? null);
  }

  private setEncoding(event: Event): void {
    const value = (event.target as HTMLInputElement | HTMLSelectElement).value;
    this.encoding.set(this.encodings.find(([encoding]) => encoding === value)?.[0] ?? null);
  }

  private setSheet(event: Event): void {
    this.sheet.set((event.target as HTMLInputElement | HTMLSelectElement).value);
  }

  private setHeaderRow(event: Event): void {
    this.headerRow.set((event.target as HTMLInputElement).checked);
  }

  private setEmptyAsNull(event: Event): void {
    this.emptyAsNull.set((event.target as HTMLInputElement).checked);
  }

  private setTable(event: Event): void {
    this.table.set((event.target as HTMLInputElement | HTMLSelectElement).value);
  }

  private mapColumn(source: string, target: string): void {
    this.mapping.update((mapping) => new Map(mapping).set(source, target === '' ? null : target));
  }

  private setNewTableName(event: Event): void {
    this.newTableName.set((event.target as HTMLInputElement | HTMLSelectElement).value);
  }

  private setPrimaryKey(event: Event): void {
    const value = (event.target as HTMLInputElement | HTMLSelectElement).value;
    this.primaryKey.set(value === '' ? null : value);
  }

  private includeColumn(source: string, event: Event): void {
    this.editColumn(source, { included: (event.target as HTMLInputElement).checked });
  }

  private renameColumn(source: string, event: Event): void {
    this.editColumn(source, { name: (event.target as HTMLInputElement | HTMLSelectElement).value });
  }

  private retypeColumn(source: string, dataType: string): void {
    this.editColumn(source, { dataType });
  }

  private editColumn(source: string, change: Partial<NewColumnDraft>): void {
    this.newColumns.update((columns) =>
      columns.map((column) => (column.source === source ? { ...column, ...change } : column)),
    );
  }

  private async import(): Promise<void> {
    const target = this.target();
    if (target === null || this.importing()) {
      return;
    }
    const { sessionId } = this.request();
    this.run.set({ kind: 'importing', rows: 0, stopping: false });
    try {
      const summary = await this.ipc.importFile(
        sessionId,
        this.path(),
        this.options(),
        target,
        (rows) => this.run.update((run) => (run.kind === 'importing' ? { ...run, rows } : run)),
      );
      this.launcher.imported(target);
      this.run.set({ kind: 'done', summary, table: target.table });
    } catch (error) {
      this.run.set({ kind: 'failed', error: toIpcError(error) });
    }
  }

  private stop(): void {
    this.run.update((run) => (run.kind === 'importing' ? { ...run, stopping: true } : run));
    void this.ipc.stop(this.request().sessionId).catch(() => undefined);
  }

  /** Esc and Cancel: while importing, Esc does nothing; Stop is the way out. */
  private dismiss(): void {
    if (!this.importing()) {
      this.launcher.close();
    }
  }
}
