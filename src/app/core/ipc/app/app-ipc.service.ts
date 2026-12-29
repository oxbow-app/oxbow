import { Service } from '@angular/core';
import { getVersion } from '@tauri-apps/api/app';
import { listen } from '@tauri-apps/api/event';
import { SettingsPane } from '@core/ipc/app/settings-pane';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { invokeCommand } from '@core/ipc/invoke-command';

/** Rust `settings_window::SETTINGS_PANE_EVENT`: the open Settings window switches pane. */
const SETTINGS_PANE_EVENT = 'settings-pane';
const PANES: readonly string[] = ['general', 'mcp'] satisfies SettingsPane[];

/** The app itself. */
@Service()
export class AppIpcService {
  /** Ends the app (Rust `quit_app`). Call it only after unsaved work was asked about and saved. */
  quit(): Promise<void> {
    return invokeCommand('quit_app');
  }

  /** Opens Settings on `pane`, or brings it to the front there when it is open. */
  openSettings(pane: SettingsPane): Promise<void> {
    return invokeCommand('open_settings', { pane });
  }

  /** In the Settings window: calls `handler` with the pane to show, until the returned function is called. */
  onSettingsPane(handler: (pane: SettingsPane) => void): Promise<() => void> {
    return listen<unknown>(SETTINGS_PANE_EVENT, (event) => {
      if (typeof event.payload === 'string' && PANES.includes(event.payload)) {
        handler(event.payload as SettingsPane);
      }
    });
  }

  /** The running version, as in `tauri.conf.json` (`0.2.0`). */
  async version(): Promise<string> {
    try {
      return await getVersion();
    } catch (rejection) {
      throw toIpcError(rejection);
    }
  }
}
