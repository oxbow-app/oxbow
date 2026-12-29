import { Component, computed, inject, resource, signal } from '@angular/core';
import { AppIpcService } from '@core/ipc/app/app-ipc.service';
import { OpenerIpcService } from '@core/ipc/app/opener-ipc.service';
import { toIpcError } from '@core/ipc/errors/to-ipc-error';
import { UpdatesIpcService } from '@updates/ipc/updates-ipc.service';
import { ButtonComponent } from '@shared/button/button.component';
import { describeIpcError } from '@shared/errors/describe-ipc-error';
import { ErrorDescription } from '@shared/errors/error-description';
import { ErrorMessageComponent } from '@shared/error-message/error-message.component';
import { SwitchComponent } from '@shared/switch/switch.component';
import { OXBOW_LINKS } from './oxbow-links';
import { reportProblemUrl } from './report-problem-url';
import { DisplaySettingsComponent } from '@settings/display-settings/display-settings.component';
import { WorkspaceSettingsComponent } from '@settings/workspace-settings/workspace-settings.component';
import { ThirdPartyLicensesSheetComponent } from '@settings/third-party-licenses/third-party-licenses-sheet.component';
import { PLATFORM } from '@shared/platform/platform.token';

/**
 * The General page of Settings, in blocks: About (the version, the author and license notice the AGPL asks the
 * app to show, and links to the release notes, the source code, to report a problem and to the third-party
 * licenses), Appearance and Code (`DisplaySettingsComponent`), Behavior
 * (`WorkspaceSettingsComponent`) and Updates (whether Oxbow looks for new versions on its own).
 */
@Component({
  selector: 'app-general-settings',
  imports: [
    ButtonComponent,
    DisplaySettingsComponent,
    ErrorMessageComponent,
    SwitchComponent,
    ThirdPartyLicensesSheetComponent,
    WorkspaceSettingsComponent,
  ],
  templateUrl: './general-settings.component.html',
  styleUrls: ['../settings-blocks.css', './general-settings.component.css'],
})
export class GeneralSettingsComponent {
  private readonly ipc = inject(UpdatesIpcService);
  private readonly platform = inject(PLATFORM);
  private readonly app = inject(AppIpcService);
  private readonly opener = inject(OpenerIpcService);

  private readonly versionResource = resource({ loader: () => this.app.version() });
  private readonly version = computed(() =>
    this.versionResource.hasValue() ? this.versionResource.value() : null,
  );

  private readonly preferences = resource({ loader: () => this.ipc.preferences() });
  /** Read only with a value: `value()` throws while the resource is in error. */
  private readonly checkAutomatically = computed(
    () => this.preferences.hasValue() && this.preferences.value().checkAutomatically,
  );
  private readonly saveError = signal<ErrorDescription | null>(null);
  private readonly linkError = signal<ErrorDescription | null>(null);
  private readonly showingLicenses = signal(false);

  /** `resource` wraps a rejection that is not an `Error` and keeps it as `cause`. */
  private readonly error = computed(() => {
    const loadError = this.preferences.error();
    return loadError
      ? describeIpcError(toIpcError(loadError.cause ?? loadError))
      : this.saveError();
  });

  private openReleaseNotes(): void {
    void this.open(OXBOW_LINKS.releaseNotes);
  }

  private openSourceCode(): void {
    void this.open(OXBOW_LINKS.sourceCode);
  }

  private reportProblem(): void {
    void this.open(reportProblemUrl(this.version(), this.platform));
  }

  private async open(url: string): Promise<void> {
    this.linkError.set(null);
    try {
      await this.opener.openUrl(url);
    } catch (error) {
      this.linkError.set(describeIpcError(toIpcError(error)));
    }
  }

  private async toggleCheck(event: Event): Promise<void> {
    const enabled = (event.target as HTMLInputElement).checked;
    this.saveError.set(null);
    try {
      this.preferences.set(await this.ipc.setCheckAutomatically(enabled));
    } catch (error) {
      this.saveError.set(describeIpcError(toIpcError(error)));
      // The switch already moved; reloading puts it back where the file has it.
      this.preferences.reload();
    }
  }
}
