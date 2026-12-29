import { Service } from '@angular/core';
import { Channel } from '@tauri-apps/api/core';
import { invokeCommand } from '@core/ipc/invoke-command';
import { ImportEvent } from './import-event';
import { ImportOptions } from './import-options';
import { ImportPreview } from './import-preview';
import { ImportSummary } from './import-summary';
import { ImportTarget } from './import-target';

/** Importing a file into a table. Every promise rejects with an `IpcError`. */
@Service()
export class ImportIpcService {
  /**
   * The file's first rows read as `options` say, with a column type for a new table in the session's
   * engine. Nothing is sent to the server.
   */
  preview(sessionId: string, path: string, options: ImportOptions): Promise<ImportPreview> {
    return invokeCommand('preview_import', { sessionId, path, options });
  }

  /**
   * Imports every row of the file into `target`, all or nothing: a failing row rejects with
   * `importRowFailed` and nothing is kept. `onProgress` hears the rows inserted so far; `stop` ends it
   * with `importStopped`.
   */
  importFile(
    sessionId: string,
    path: string,
    options: ImportOptions,
    target: ImportTarget,
    onProgress: (rowsImported: number) => void = () => undefined,
  ): Promise<ImportSummary> {
    const channel = new Channel<ImportEvent>();
    channel.onmessage = (event) => onProgress(event.rowsImported);
    return invokeCommand('import_file', { sessionId, path, options, target, onEvent: channel });
  }

  /** Stops the session's import, if one runs. */
  stop(sessionId: string): Promise<void> {
    return invokeCommand('stop_import', { sessionId });
  }
}
