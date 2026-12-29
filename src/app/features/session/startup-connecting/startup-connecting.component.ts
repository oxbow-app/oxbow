import { Component, inject } from '@angular/core';
import { LastConnectionService } from '@session/last-connection/last-connection.service';
import { PLATFORM } from '@shared/platform/platform.token';
import { WindowControlsComponent } from '@shared/window-chrome/window-controls/window-controls.component';

/**
 * The empty window Oxbow shows at startup while it reads which connection to reopen, a moment before the
 * workspace shows that connection (see `LastConnectionService.reopen`). It names nothing, so it never flashes.
 */
@Component({
  selector: 'app-startup-connecting',
  imports: [WindowControlsComponent],
  templateUrl: './startup-connecting.component.html',
  styleUrl: './startup-connecting.component.css',
})
export class StartupConnectingComponent {
  private readonly windowChrome = inject(PLATFORM) !== 'macos';

  constructor() {
    void inject(LastConnectionService).reopen();
  }
}
