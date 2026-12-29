import { NgTemplateOutlet } from '@angular/common';
import { Component, computed, inject } from '@angular/core';
import { ButtonComponent } from '@shared/button/button.component';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { UpdatesService } from '@updates/updates.service';
import { PLATFORM } from '@shared/platform/platform.token';

/**
 * The floating notice in the main window for a new version: what was found, the download and Install and
 * Restart. Shows nothing while there is nothing to say.
 */
@Component({
  selector: 'app-update-notice',
  imports: [ButtonComponent, ErrorMessageComponent, NgTemplateOutlet],
  templateUrl: './update-notice.component.html',
  styleUrl: './update-notice.component.css',
})
export class UpdateNoticeComponent {
  private readonly updates = inject(UpdatesService);
  /**
   * Each version is signed anew on macOS, so the Keychain asks once for the Mac password after an update; Always
   * Allow stops it asking again for that version. Other systems' stores do not ask.
   */
  private readonly isMac = inject(PLATFORM) === 'macos';

  /** The download as a whole percent, or null while its size is unknown. */
  private readonly percent = computed(() => {
    const state = this.updates.state();
    if (state.kind !== 'downloading' || state.fraction === null) {
      return null;
    }
    return Math.round(state.fraction * 100);
  });
}
