import { Service } from '@angular/core';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { WindowTheme } from './window-theme';

/** Rust `full_screen::FULL_SCREEN_EVENT`: the window started entering or leaving full screen. */
const FULL_SCREEN_EVENT = 'window-full-screen';

/** This window, as the operating system sees it. Rejects with an `IpcError`. */
@Service()
export class WindowIpcService {
  /** Light or dark title bar, menus and system controls; `null` follows macOS. */
  async setTheme(theme: WindowTheme): Promise<void> {
    try {
      const { getCurrentWindow } = await import('@tauri-apps/api/window');
      await getCurrentWindow().setTheme(theme);
    } catch (rejection) {
      throw toIpcError(rejection);
    }
  }

  /** Draws this window's page at `scale` (1 is actual size), layout included, like a browser's zoom. */
  async setZoom(scale: number): Promise<void> {
    try {
      const { getCurrentWebview } = await import('@tauri-apps/api/webview');
      await getCurrentWebview().setZoom(scale);
    } catch (rejection) {
      throw toIpcError(rejection);
    }
  }

  /** The smallest size the user can resize the window to, in logical pixels (CSS pixels at actual size). */
  async setMinSize(width: number, height: number): Promise<void> {
    try {
      const { getCurrentWindow, LogicalSize } = await import('@tauri-apps/api/window');
      await getCurrentWindow().setMinSize(new LogicalSize(width, height));
    } catch (rejection) {
      throw toIpcError(rejection);
    }
  }

  /** The window's own buttons on Windows and Linux, where it has no title bar. */
  async minimize(): Promise<void> {
    try {
      const { getCurrentWindow } = await import('@tauri-apps/api/window');
      await getCurrentWindow().minimize();
    } catch (rejection) {
      throw toIpcError(rejection);
    }
  }

  async toggleMaximize(): Promise<void> {
    try {
      const { getCurrentWindow } = await import('@tauri-apps/api/window');
      await getCurrentWindow().toggleMaximize();
    } catch (rejection) {
      throw toIpcError(rejection);
    }
  }

  /** Asks to close: the main window then quits through the frontend, like Quit (Rust `menu::quit_on_close`). */
  async close(): Promise<void> {
    try {
      const { getCurrentWindow } = await import('@tauri-apps/api/window');
      await getCurrentWindow().close();
    } catch (rejection) {
      throw toIpcError(rejection);
    }
  }

  /** Calls `handler` with whether the window is maximized now and after every resize, until the returned function is called. */
  async onMaximizedChange(handler: (maximized: boolean) => void): Promise<() => void> {
    try {
      const { getCurrentWindow } = await import('@tauri-apps/api/window');
      const window = getCurrentWindow();
      handler(await window.isMaximized());
      return await window.onResized(() => void window.isMaximized().then(handler));
    } catch (rejection) {
      throw toIpcError(rejection);
    }
  }

  /**
   * macOS only: calls `handler` with whether the window is full screen now, then `true` as soon as it starts
   * entering full screen and `false` as soon as it starts leaving (Rust `full_screen::FULL_SCREEN_EVENT`, from
   * AppKit's notifications, which come before the animation, unlike resize events), until the returned function
   * is called.
   */
  async onFullscreenChange(handler: (fullscreen: boolean) => void): Promise<() => void> {
    try {
      const { getCurrentWindow } = await import('@tauri-apps/api/window');
      const window = getCurrentWindow();
      const unlisten = await window.listen<unknown>(FULL_SCREEN_EVENT, (event) => {
        if (typeof event.payload === 'boolean') {
          handler(event.payload);
        }
      });
      handler(await window.isFullscreen());
      return unlisten;
    } catch (rejection) {
      throw toIpcError(rejection);
    }
  }
}
