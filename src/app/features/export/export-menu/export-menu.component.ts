import {
  Component,
  computed,
  inject,
  input,
  linkedSignal,
  WritableSignal,
  signal,
} from '@angular/core';
import { LucideDownload } from '@lucide/angular';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { CsvDelimiter, ExportOptions } from '@export/ipc/export-options';
import { clampedSelection } from '@export/clamped-selection';
import { countLabel } from '@export/count-label';
import { defaultFileName } from '@export/default-file-name';
import { exportHint } from '@export/export-hint';
import { ExportSelectionsService } from '@export/export-selections.service';
import { ExportPreferencesService } from '@export/export-preferences.service';
import { ExportStatusesService } from '@export/export-statuses.service';
import { exportSourceFor } from '@export/export-source-for';
import { fieldValue } from '@export/field-value';
import { FORMAT_SPECS } from '@export/format-specs';
import { ExportScope } from '@export/models/scope-option';
import { ExportStatus } from '@export/models/export-status';
import { ExportTarget } from '@export/models/export-target';
import { ResultExporterService } from '@export/result-exporter.service';
import { scopeOptions } from '@export/scope-options';
import { ButtonComponent } from '@shared/button/button.component';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { PopupButtonComponent } from '@shared/popup-button/popup-button.component';
import { Segment } from '@shared/segmented-control/models/segment';
import { SegmentedControlComponent } from '@shared/segmented-control/segmented-control.component';
import { TextFieldComponent } from '@shared/text-field/text-field.component';

/** How long "Copied" and "Saved" stay on their buttons before the labels go back. */
const COPIED_MS = 1500;

const DELIMITERS: readonly Segment<CsvDelimiter>[] = [
  { value: 'comma', label: 'Comma' },
  { value: 'semicolon', label: 'Semicolon' },
];

/**
 * The Export button of the status bar and its popover: format, rows (current page, all loaded rows, the grid's
 * selection, or the query run again into a file), the format's options, then Copy or Save…. Copy turns into
 * "Copied" for a moment, in place; Save asks where with the save panel, shows the rows written while a re-run streams, and offers
 * Cancel. A native `popover`, so `Esc` and a click outside close it.
 */
@Component({
  selector: 'app-export-menu',
  imports: [
    ButtonComponent,
    ErrorMessageComponent,
    IconButtonComponent,
    PopupButtonComponent,
    SegmentedControlComponent,
    TextFieldComponent,
    LucideDownload,
  ],
  templateUrl: './export-menu.component.html',
  styleUrl: './export-menu.component.css',
})
export class ExportMenuComponent {
  private readonly exporter = inject(ResultExporterService);
  private readonly selections = inject(ExportSelectionsService);
  private readonly statuses = inject(ExportStatusesService);

  readonly target = input.required<ExportTarget>();

  private readonly id = `ox-export-${crypto.randomUUID()}`;
  private readonly anchor = `--${this.id}`;
  private readonly formats = FORMAT_SPECS;
  private readonly delimiters = DELIMITERS;

  /** The format and its options, as last chosen (`ExportPreferencesService` keeps them across launches). */
  private readonly preferences = inject(ExportPreferencesService);
  private readonly format = this.preferences.format;
  private readonly delimiter = this.preferences.delimiter;
  private readonly includeHeader = this.preferences.includeHeader;
  private readonly nullAsText = this.preferences.nullAsText;
  private readonly decimalsAsNumbers = this.preferences.decimalsAsNumbers;
  private readonly byteOrderMark = this.preferences.byteOrderMark;
  /** The INSERT target: the browsed table, or a placeholder name for an editor result. */
  private readonly tableName = linkedSignal(() => {
    const origin = this.target().origin;
    return origin.kind === 'table' ? origin.table.table : 'table_name';
  });
  /** Kept per result, so an export keeps its progress when the user moves to another tab and back. */
  private readonly status = computed(() => this.statuses.of(this.target().run)());

  private readonly spec = computed(
    () => FORMAT_SPECS.find((spec) => spec.format === this.format()) ?? FORMAT_SPECS[0],
  );
  private readonly selection = computed(() => {
    const run = this.target().run;
    return clampedSelection(this.selections.of(run), run.rows().length);
  });
  private readonly scopes = computed(() => scopeOptions(this.target(), this.selection()));
  /** The chosen rows; `effectiveScope` falls back to the current page while the choice does not apply. */
  private readonly scope = signal<ExportScope>('page');
  private readonly effectiveScope = computed<ExportScope>(() => {
    const chosen = this.scope();
    return this.scopes().some((option) => option.value === chosen && option.available)
      ? chosen
      : 'page';
  });
  private readonly hint = computed(() =>
    exportHint(this.target(), this.effectiveScope(), this.spec()),
  );
  private readonly source = computed(() =>
    exportSourceFor(this.target(), this.effectiveScope(), this.selection()),
  );
  private readonly busy = computed(() => {
    const kind = this.status().kind;
    return kind === 'copying' || kind === 'saving';
  });
  private readonly canCopy = computed(
    () =>
      this.spec().copyable &&
      this.effectiveScope() !== 'rerun' &&
      this.source() !== null &&
      !this.busy(),
  );
  private readonly canSave = computed(() => this.source() !== null && !this.busy());
  private readonly progress = computed(() => {
    const status = this.status();
    if (status.kind !== 'saving') {
      return null;
    }
    return status.rowsWritten === 0
      ? 'Saving…'
      : `Saving… ${countLabel(status.rowsWritten, 'row')}`;
  });
  /** The Save button's own label: it turns into Saving… and Saved in place, so the panel never resizes. */
  private readonly saveLabel = computed(() => {
    const kind = this.status().kind;
    if (kind === 'saving') {
      return 'Saving…';
    }
    return kind === 'saved' ? 'Saved' : 'Save…';
  });
  private readonly savedLabel = computed(() => {
    const status = this.status();
    return status.kind === 'saved' ? `Saved ${countLabel(status.rowsWritten, 'row')}.` : null;
  });

  /**
   * Puts Copied or Saved back to idle. It is left running when the menu goes (another tab): it only touches the
   * result's status, which outlives the menu.
   */
  private copiedTimer: ReturnType<typeof setTimeout> | undefined;

  private chooseFormat(event: Event): void {
    const value = fieldValue(event);
    const spec = FORMAT_SPECS.find((candidate) => candidate.format === value);
    if (spec !== undefined) {
      this.preferences.setFormat(spec.format);
    }
  }

  private chooseScope(event: Event): void {
    const value = fieldValue(event);
    const option = this.scopes().find((candidate) => candidate.value === value);
    if (option?.available) {
      this.scope.set(option.value);
    }
  }

  private editTableName(event: Event): void {
    const value = fieldValue(event);
    if (value !== null) {
      this.tableName.set(value);
    }
  }

  private async copy(): Promise<void> {
    const source = this.source();
    if (source === null || !this.canCopy()) {
      return;
    }
    const status = this.statuses.of(this.target().run);
    clearTimeout(this.copiedTimer);
    status.set({ kind: 'copying' });
    try {
      await this.exporter.copy(source, this.format(), this.options());
      status.set({ kind: 'copied' });
      this.copiedTimer = setTimeout(() => settle(status, 'copied'), COPIED_MS);
    } catch (failure) {
      status.set({ kind: 'failed', error: describeIpcError(toIpcError(failure)) });
    }
  }

  private async save(event: Event): Promise<void> {
    event.preventDefault();
    const source = this.source();
    if (source === null || !this.canSave()) {
      return;
    }
    const cancellable = source.kind === 'query' || source.kind === 'table';
    const fileName = defaultFileName(this.target().origin, this.spec().extension, new Date());
    const status = this.statuses.of(this.target().run);
    status.set({ kind: 'saving', rowsWritten: 0, cancellable });
    try {
      const written = await this.exporter.save(
        source,
        this.format(),
        this.options(),
        fileName,
        (rowsWritten) => status.set({ kind: 'saving', rowsWritten, cancellable }),
      );
      status.set(written === null ? { kind: 'idle' } : { kind: 'saved', rowsWritten: written });
      clearTimeout(this.copiedTimer);
      this.copiedTimer = setTimeout(() => settle(status, 'saved'), COPIED_MS);
    } catch (failure) {
      const error = toIpcError(failure);
      status.set(
        error.kind === 'cancelled'
          ? { kind: 'cancelled' }
          : { kind: 'failed', error: describeIpcError(error) },
      );
    }
  }

  private cancel(): void {
    const sessionId = this.target().sessionId;
    if (sessionId !== null) {
      this.exporter.cancel(sessionId).catch(() => undefined);
    }
  }

  private options(): ExportOptions {
    const origin = this.target().origin;
    return {
      delimiter: this.delimiter(),
      includeHeader: this.includeHeader(),
      nullAsText: this.nullAsText(),
      decimalsAsNumbers: this.decimalsAsNumbers(),
      byteOrderMark: this.byteOrderMark(),
      table: {
        schema: origin.kind === 'table' ? origin.table.schema : null,
        table: this.tableName().trim(),
      },
    };
  }
}

/** Puts a Copied or Saved confirmation back to idle, unless another export has started since. */
function settle(status: WritableSignal<ExportStatus>, shown: 'copied' | 'saved'): void {
  if (status().kind === shown) {
    status.set({ kind: 'idle' });
  }
}
