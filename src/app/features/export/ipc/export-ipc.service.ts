import { Service } from '@angular/core';
import { Channel } from '@tauri-apps/api/core';
import { invokeCommand } from '@core/ipc/invoke-command';
import { ExportEvent } from './export-event';
import { ExportFileResult } from './export-file-result';
import { ExportFormat } from '@core/ipc/common/export-format';
import { ExportOptions } from './export-options';
import { ExportSource } from './export-source';

/** Exporting results. Every promise rejects with an `IpcError`. */
@Service()
export class ExportIpcService {
  /**
   * The export as text, for the clipboard. Only loaded rows (`result` and `rows` sources): a `query` or
   * `table` source rejects with `needsLoadedRows`, and `xlsx` with `notText`.
   */
  exportToString(
    source: ExportSource,
    format: ExportFormat,
    options: ExportOptions,
  ): Promise<string> {
    return invokeCommand('export_to_string', { source, format, options });
  }

  /**
   * Writes the export to `path`, atomically (a failed or cancelled export leaves no file). A `query` or
   * `table` source runs again and streams every row; `onProgress` hears the rows written so far, and
   * `SessionsIpc.cancel` on its session stops it (the promise then rejects with `cancelled`).
   */
  exportToFile(
    source: ExportSource,
    format: ExportFormat,
    options: ExportOptions,
    path: string,
    onProgress: (rowsWritten: number) => void = () => undefined,
  ): Promise<ExportFileResult> {
    const channel = new Channel<ExportEvent>();
    channel.onmessage = (event) => onProgress(event.rowsWritten);
    return invokeCommand('export_to_file', { source, format, options, path, onEvent: channel });
  }
}
