import { Service } from '@angular/core';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';

/**
 * Opens web pages in the default browser (Tauri's opener plugin, loaded on first use). The capability lets it
 * open only Oxbow's releases repository. Rejects with an `IpcError`.
 */
@Service()
export class OpenerIpcService {
  async openUrl(url: string): Promise<void> {
    try {
      const { openUrl } = await import('@tauri-apps/plugin-opener');
      await openUrl(url);
    } catch (rejection) {
      throw toIpcError(rejection);
    }
  }
}
