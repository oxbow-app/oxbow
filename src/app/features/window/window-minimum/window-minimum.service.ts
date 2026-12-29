import { effect, inject, Service, Signal } from '@angular/core';
import { WindowIpcService } from '@core/ipc/app/window-ipc.service';
import { ZoomService } from '@shared/display/zoom.service';

/** The window's minimum height in `tauri.conf.json`, unchanged: only the minimum width follows the sidebar. */
const MIN_HEIGHT = 560;

/**
 * Keeps the main window from getting narrower than its sidebar plus the room the tabs need, like a macOS split
 * view: shrinking the window never squeezes the sidebar or the toolbars, it just stops at that width. The minimum
 * grows with the interface zoom, which draws every CSS pixel larger.
 */
@Service()
export class WindowMinimumService {
  private readonly windows = inject(WindowIpcService);
  private readonly zoom = inject(ZoomService).zoom;

  /**
   * Follows `sidebarWidth` (CSS pixels) while the caller lives. Call it from a component's field initializer or
   * constructor, which gives the effect its owner.
   */
  follow(sidebarWidth: Signal<number>, contentMinWidth: number): void {
    effect(() => {
      const zoom = this.zoom();
      const width = Math.ceil((sidebarWidth() + contentMinWidth) * zoom);
      // Best effort: without it the window only keeps its configured minimum.
      void this.windows.setMinSize(width, MIN_HEIGHT).catch(() => undefined);
    });
  }
}
