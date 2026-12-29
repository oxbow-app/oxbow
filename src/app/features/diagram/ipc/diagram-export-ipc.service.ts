import { Service } from '@angular/core';
import { invokeCommand } from '@core/ipc/invoke-command';

/** Writes the image of a diagram. The promise rejects with an `IpcError`. */
@Service()
export class DiagramExportIpcService {
  /**
   * Writes `bytes` to the file at `path`, replacing any file there. The bytes travel as the raw request body
   * (a big PNG as a JSON array would be slow) and the path in a header, percent-encoded.
   */
  writeImage(path: string, bytes: Uint8Array): Promise<void> {
    return invokeCommand('write_diagram_image', bytes, {
      headers: { 'oxbow-path': encodeURIComponent(path) },
    });
  }
}
