import { Service } from '@angular/core';
import { Channel } from '@tauri-apps/api/core';
import { invokeCommand } from '@core/ipc/invoke-command';
import { AvailableUpdate } from './available-update';
import { DownloadProgress } from './download-progress';
import { UpdatePreferences } from './update-preferences';

/**
 * New versions of Oxbow: check, download and install are separate steps so the user is asked between them.
 * Every promise rejects with an `IpcError`.
 */
@Service()
export class UpdatesIpcService {
  preferences(): Promise<UpdatePreferences> {
    return invokeCommand('update_preferences');
  }

  setCheckAutomatically(enabled: boolean): Promise<UpdatePreferences> {
    return invokeCommand('set_check_for_updates', { enabled });
  }

  /** The newer version, or null when the running one is the newest. */
  check(): Promise<AvailableUpdate | null> {
    return invokeCommand('check_for_update');
  }

  /** Downloads the version the last check found and verifies its signature. */
  download(onProgress: (progress: DownloadProgress) => void = () => undefined): Promise<void> {
    const channel = new Channel<DownloadProgress>();
    channel.onmessage = onProgress;
    return invokeCommand('download_update', { onProgress: channel });
  }

  /**
   * Installs the downloaded version and restarts the app into it, so it only settles on failure. Call it
   * after unsaved work was asked about and saved, as for Quit.
   */
  install(): Promise<void> {
    return invokeCommand('install_update');
  }
}
