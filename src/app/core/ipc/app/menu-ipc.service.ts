import { Service, inject } from '@angular/core';
import { listen } from '@tauri-apps/api/event';
import { isMenuAction } from '@core/ipc/app/is-menu-action';
import { MenuAction } from '@core/ipc/app/menu-action';
import { invokeCommand } from '@core/ipc/invoke-command';
import { PAGE_ZOOM } from '@core/ipc/app/page-zoom.token';

/** The event Rust emits (`menu::MENU_ACTION_EVENT`) when a workspace item of the native menu is chosen. */
const MENU_ACTION_EVENT = 'menu-action';

/**
 * The native app menu: choices on its workspace items (New Tab, Close Tab, Run, Run All, Stop, Transpose), and on
 * Windows and Linux opening it as a popup from the ≡ button.
 */
@Service()
export class MenuIpcService {
  private readonly zoom = inject(PAGE_ZOOM);

  /** Calls `handler` for every chosen item until the returned function is called. */
  onAction(handler: (action: MenuAction) => void): Promise<() => void> {
    return listen<unknown>(MENU_ACTION_EVENT, (event) => {
      if (isMenuAction(event.payload)) {
        handler(event.payload);
      }
    });
  }

  /**
   * Opens the app menu at `x`, `y` (CSS pixels from the window's top left, which the zoom makes larger than the
   * window's). Windows and Linux only.
   */
  openAppMenu(x: number, y: number, enabledActions: readonly MenuAction[]): Promise<void> {
    const scale = this.zoom();
    return invokeCommand('open_app_menu', { x: x * scale, y: y * scale, enabledActions });
  }
}
