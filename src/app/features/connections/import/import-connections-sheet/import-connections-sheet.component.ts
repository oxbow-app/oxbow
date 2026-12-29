import { Component, computed, inject, linkedSignal, output, resource, signal } from '@angular/core';
import { LucideLoaderCircle } from '@lucide/angular';
import { ConnectionAddressPipe } from '@connections/connection-address.pipe';
import { ConnectionImportIpcService } from '@connections/import/ipc/connection-import-ipc.service';
import { ImportOutcome } from '@connections/import/ipc/import-outcome';
import { SOURCE_LABELS } from '@connections/import/source-labels';
import { toSourceSections } from '@connections/import/to-source-sections';
import { IpcError } from '@core/ipc/errors/ipc-error';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { ButtonComponent } from '@shared/button/button.component';
import { EngineLabelPipe } from '@shared/engines/engine-label.pipe';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { SheetComponent } from '@shared/sheet/sheet.component';

/**
 * Import Connections: looks for connections in TablePlus, DBeaver, DataGrip, `~/.pgpass` and `~/.my.cnf` as it
 * opens, and lists them by source with a check box each. Every one is checked except those Oxbow has already.
 * Import saves the checked ones in a group per source, emits `imported`, and says how many came without their
 * password; Done or `Esc` emits `closed`.
 */
@Component({
  selector: 'app-import-connections-sheet',
  imports: [
    ButtonComponent,
    ConnectionAddressPipe,
    EngineLabelPipe,
    ErrorMessageComponent,
    LucideLoaderCircle,
    SheetComponent,
  ],
  templateUrl: './import-connections-sheet.component.html',
  styleUrl: './import-connections-sheet.component.css',
})
export class ImportConnectionsSheetComponent {
  private readonly ipc = inject(ConnectionImportIpcService);

  /** The connections were saved: the list loads them and their groups. */
  readonly imported = output<ImportOutcome>();
  readonly closed = output<void>();

  private readonly scan = resource({ loader: () => this.ipc.scan() });
  private readonly scanning = computed(() => this.scan.isLoading());
  private readonly scanError = computed(() => {
    const error = this.scan.error();
    return error === undefined ? null : describeIpcError(toIpcError(error.cause ?? error));
  });
  private readonly sections = computed(() =>
    this.scan.hasValue() ? toSourceSections(this.scan.value()) : [],
  );
  private readonly foundAny = computed(() =>
    this.sections().some((section) => section.connections.length > 0),
  );
  /** "Nothing found for TablePlus and DataGrip.", for the sources that are not on this computer. */
  private readonly absentNote = computed(() => {
    const absent = this.scan.hasValue()
      ? this.scan
          .value()
          .sources.filter((source) => !source.present)
          .map((source) => SOURCE_LABELS[source.source])
      : [];
    return absent.length === 0 ? null : `Not found on this computer: ${absent.join(', ')}.`;
  });

  /** The keys to import: at first every connection Oxbow doesn't have yet. */
  private readonly selected = linkedSignal<ReadonlySet<string>>(() => {
    const report = this.scan.hasValue() ? this.scan.value() : null;
    return new Set(
      (report?.connections ?? [])
        .filter((found) => found.duplicateOf === null)
        .map((found) => found.key),
    );
  });
  /** The sections with each connection's check box state. */
  private readonly listed = computed(() => {
    const selected = this.selected();
    return this.sections().map((section) => ({
      ...section,
      connections: section.connections.map((row) => ({ ...row, checked: selected.has(row.key) })),
    }));
  });
  private readonly nothingSelected = computed(() => this.selected().size === 0);
  private readonly importLabel = computed(() => {
    const count = this.selected().size;
    return count === 1 ? 'Import 1 Connection' : `Import ${count} Connections`;
  });

  private readonly importing = signal(false);
  private readonly importError = signal<IpcError | null>(null);
  private readonly importErrorDescription = computed(() => {
    const error = this.importError();
    return error === null ? null : describeIpcError(error);
  });
  private readonly outcome = signal<ImportOutcome | null>(null);
  private readonly outcomeText = computed(() => {
    const outcome = this.outcome();
    if (outcome === null) {
      return null;
    }
    const imported =
      outcome.imported === 1
        ? 'Imported 1 connection, in a folder named after where it came from.'
        : `Imported ${outcome.imported} connections, in a folder for each place they came from.`;
    if (outcome.withoutPassword === 0) {
      return imported;
    }
    const without =
      outcome.withoutPassword === 1
        ? '1 came without its password: enter it in the connection’s form.'
        : `${outcome.withoutPassword} came without their passwords: enter them in each connection’s form.`;
    return `${imported} ${without}`;
  });

  private toggle(key: string, event: Event): void {
    const checked = event.target instanceof HTMLInputElement && event.target.checked;
    this.selected.update((selected) => {
      const next = new Set(selected);
      if (checked) {
        next.add(key);
      } else {
        next.delete(key);
      }
      return next;
    });
  }

  private async import(): Promise<void> {
    if (this.selected().size === 0 || this.importing()) {
      return;
    }
    this.importing.set(true);
    this.importError.set(null);
    try {
      const outcome = await this.ipc.import([...this.selected()]);
      this.outcome.set(outcome);
      this.imported.emit(outcome);
    } catch (error) {
      this.importError.set(toIpcError(error));
    } finally {
      this.importing.set(false);
    }
  }
}
