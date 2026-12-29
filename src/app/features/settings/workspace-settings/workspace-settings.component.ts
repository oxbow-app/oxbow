import { Component, inject } from '@angular/core';
import { PAGE_SIZE_OPTIONS } from '@shared/preferences/page-size-options';
import { PopupButtonComponent } from '@shared/popup-button/popup-button.component';
import { WorkspacePreferencesService } from '@shared/preferences/workspace-preferences.service';
import { SwitchComponent } from '@shared/switch/switch.component';

/**
 * How the workspace starts, in Settings > General: the rows per page of new results and tables, and whether Oxbow
 * opens the connection of last time with its tabs, and whether Manual Commit starts its transaction on reads too.
 */
@Component({
  selector: 'app-workspace-settings',
  imports: [PopupButtonComponent, SwitchComponent],
  templateUrl: './workspace-settings.component.html',
  styleUrls: ['../settings-blocks.css', './workspace-settings.component.css'],
})
export class WorkspaceSettingsComponent {
  private readonly preferences = inject(WorkspacePreferencesService);

  private readonly pageSizes = PAGE_SIZE_OPTIONS;
  private readonly pageSize = this.preferences.pageSize;
  private readonly reopen = this.preferences.reopenLastConnection;
  private readonly beginOnReads = this.preferences.beginOnReads;

  private setPageSize(event: Event): void {
    this.preferences.setPageSize(Number((event.target as HTMLSelectElement).value));
  }

  private setBeginOnReads(event: Event): void {
    this.preferences.setBeginOnReads((event.target as HTMLInputElement).checked);
  }

  private setReopen(event: Event): void {
    this.preferences.setReopenLastConnection((event.target as HTMLInputElement).checked);
  }
}
