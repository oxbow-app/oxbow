import { DOCUMENT, Directive, inject } from '@angular/core';
import { WindowIpcService } from '@core/ipc/app/window-ipc.service';
import { unlistenOnDestroy } from '@core/ipc/unlisten-on-destroy';
import { PLATFORM } from '@shared/platform/platform.token';

/**
 * Sets `data-window-fullscreen` on `<html>` while the window is full screen on macOS, where the traffic lights
 * hide and the strip kept for them collapses (`--size-titlebar` in `tokens.css`), as native apps do. Windows
 * and Linux keep the strip: it holds the ≡ menu button and the window buttons. Applied once, on the root.
 */
@Directive({ selector: '[appWindowFullscreen]' })
export class WindowFullscreenDirective {
  private readonly document = inject(DOCUMENT);
  private readonly window = inject(WindowIpcService);

  constructor() {
    if (inject(PLATFORM) !== 'macos') {
      return;
    }
    // Outside the Tauri window there is no full screen to follow; the strip stays.
    unlistenOnDestroy(
      this.window.onFullscreenChange((fullscreen) => this.setFullscreen(fullscreen)),
    );
  }

  private setFullscreen(fullscreen: boolean): void {
    this.document.documentElement.toggleAttribute('data-window-fullscreen', fullscreen);
  }
}
