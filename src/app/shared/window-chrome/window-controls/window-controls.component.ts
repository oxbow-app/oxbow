import { Component, inject, input, signal } from '@angular/core';
import { WindowIpcService } from '@core/ipc/app/window-ipc.service';
import { WindowCloseIconComponent } from '@shared/window-chrome/icons/window-close-icon.component';
import { WindowMaximizeIconComponent } from '@shared/window-chrome/icons/window-maximize-icon.component';
import { WindowMinimizeIconComponent } from '@shared/window-chrome/icons/window-minimize-icon.component';
import { WindowRestoreIconComponent } from '@shared/window-chrome/icons/window-restore-icon.component';
import { unlistenOnDestroy } from '@core/ipc/unlisten-on-destroy';

/**
 * Minimize, maximize (restore while maximized) and close, drawn at the trailing end of the window's top bar on
 * Windows and Linux, where the window has no title bar. `closeOnly` leaves just close, for windows that do not
 * minimize or maximize (Settings). They fill the bar's height; close turns red on hover, as on Windows.
 */
@Component({
  selector: 'ox-window-controls',
  imports: [
    WindowCloseIconComponent,
    WindowMaximizeIconComponent,
    WindowMinimizeIconComponent,
    WindowRestoreIconComponent,
  ],
  templateUrl: './window-controls.component.html',
  styleUrl: './window-controls.component.css',
})
export class WindowControlsComponent {
  private readonly window = inject(WindowIpcService);

  readonly closeOnly = input(false);

  private readonly maximized = signal(false);

  constructor() {
    // Outside the Tauri window there is no window to follow; the buttons stay as they are.
    unlistenOnDestroy(this.window.onMaximizedChange((maximized) => this.maximized.set(maximized)));
  }

  private minimize(): void {
    void this.window.minimize().catch(() => undefined);
  }

  private toggleMaximize(): void {
    void this.window.toggleMaximize().catch(() => undefined);
  }

  private close(): void {
    void this.window.close().catch(() => undefined);
  }
}
