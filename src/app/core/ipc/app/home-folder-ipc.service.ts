import { Service } from '@angular/core';
import { homeDir } from '@tauri-apps/api/path';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';

/**
 * The user's home folder, to show paths under it as `~/…`. It does not change while the app runs, so the
 * first answer is kept (a failed one is not, and the next call asks again). Rejects with an `IpcError`.
 */
@Service()
export class HomeFolderIpcService {
  private pending: Promise<string> | null = null;

  homeFolder(): Promise<string> {
    if (this.pending === null) {
      this.pending = this.resolve();
    }
    return this.pending;
  }

  private async resolve(): Promise<string> {
    try {
      return await homeDir();
    } catch (rejection) {
      this.pending = null;
      throw toIpcError(rejection);
    }
  }
}
