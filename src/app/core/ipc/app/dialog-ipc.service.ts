import { Service } from '@angular/core';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { FileFilter } from '@core/ipc/app/file-filter';

/**
 * The native save and open panels (Tauri's dialog plugin, loaded on first use so it stays out of the first
 * paint). Resolve with null when the user cancels; reject with an `IpcError`.
 */
@Service()
export class DialogIpcService {
  /** The path to save to, starting at `defaultPath` (a file name or a full path). */
  async savePath(defaultPath: string, filters: readonly FileFilter[] = []): Promise<string | null> {
    try {
      const { save } = await import('@tauri-apps/plugin-dialog');
      return await save({ defaultPath, filters: filters.map((filter) => ({ ...filter })) });
    } catch (rejection) {
      throw toIpcError(rejection);
    }
  }

  /** One existing folder; `title` says what to choose. */
  async openFolder(title?: string): Promise<string | null> {
    try {
      const { open } = await import('@tauri-apps/plugin-dialog');
      const path = await open({ multiple: false, directory: true, title });
      return typeof path === 'string' ? path : null;
    } catch (rejection) {
      throw toIpcError(rejection);
    }
  }

  /** One existing file to open. */
  async openFile(filters: readonly FileFilter[] = []): Promise<string | null> {
    try {
      const { open } = await import('@tauri-apps/plugin-dialog');
      const path = await open({
        multiple: false,
        directory: false,
        filters: filters.map((filter) => ({ ...filter })),
      });
      return typeof path === 'string' ? path : null;
    } catch (rejection) {
      throw toIpcError(rejection);
    }
  }
}
