import { Service, WritableSignal, signal } from '@angular/core';
import { QueryRun } from '@core/ipc/sessions/run/query-run';
import { ExportStatus } from '@export/models/export-status';

/**
 * The export status of each result. One Export menu shows the active tab's result, so the status lives here: a
 * save running in one tab keeps its progress and Cancel when the user comes back, and never shows in another.
 */
@Service()
export class ExportStatusesService {
  private readonly byRun = new WeakMap<QueryRun, WritableSignal<ExportStatus>>();

  of(run: QueryRun): WritableSignal<ExportStatus> {
    const known = this.byRun.get(run);
    if (known !== undefined) {
      return known;
    }
    const status = signal<ExportStatus>({ kind: 'idle' });
    this.byRun.set(run, status);
    return status;
  }
}
