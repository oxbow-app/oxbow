import { Service, inject } from '@angular/core';
import { DialogIpcService } from '@core/ipc/app/dialog-ipc.service';
import { ExportIpcService } from '@export/ipc/export-ipc.service';
import { ExportFormat } from '@core/ipc/common/export-format';
import { ExportOptions } from '@export/ipc/export-options';
import { ExportSource } from '@export/ipc/export-source';
import { SessionsIpcService } from '@core/ipc/sessions/sessions-ipc.service';
import { FORMAT_SPECS } from './format-specs';
import { CLIPBOARD } from '@shared/clipboard/clipboard.token';

/**
 * The Export menu's actions: Copy puts the export on the clipboard, Save asks where with the save panel and
 * writes the file, Cancel stops a re-run on its session. Rejects with an `IpcError`.
 */
@Service()
export class ResultExporterService {
  private readonly exports = inject(ExportIpcService);
  private readonly dialogs = inject(DialogIpcService);
  private readonly sessions = inject(SessionsIpcService);
  private readonly clipboard = inject(CLIPBOARD);

  async copy(source: ExportSource, format: ExportFormat, options: ExportOptions): Promise<void> {
    const text = await this.exports.exportToString(source, format, options);
    await this.clipboard(text);
  }

  /**
   * Asks for a path (starting at `fileName`) and writes the file there. Resolves with the rows written, or
   * null when the user closed the save panel.
   */
  async save(
    source: ExportSource,
    format: ExportFormat,
    options: ExportOptions,
    fileName: string,
    onProgress: (rowsWritten: number) => void,
  ): Promise<number | null> {
    const spec = FORMAT_SPECS.find((candidate) => candidate.format === format);
    const filters = spec ? [{ name: spec.label, extensions: [spec.extension] }] : [];
    const path = await this.dialogs.savePath(fileName, filters);
    if (path === null) {
      return null;
    }
    const result = await this.exports.exportToFile(source, format, options, path, onProgress);
    return result.rowsWritten;
  }

  /** Stops a re-run export: it is a statement on the session like any other. */
  cancel(sessionId: string): Promise<void> {
    return this.sessions.cancel(sessionId);
  }
}
