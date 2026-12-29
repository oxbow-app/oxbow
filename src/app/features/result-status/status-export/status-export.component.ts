import { Component, computed, inject } from '@angular/core';
import { LucideDownload } from '@lucide/angular';
import { ExportMenuComponent } from '@export/export-menu/export-menu.component';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { ActiveExportTargetService } from '@result-status/active-export-target.service';

/**
 * The far right of the status bar: the Export button of the active tab's result. While the tab has nothing to
 * export it shows the same icon disabled, so the bar does not shift.
 */
@Component({
  selector: 'app-status-export',
  imports: [ExportMenuComponent, IconButtonComponent, LucideDownload],
  templateUrl: './status-export.component.html',
})
export class StatusExportComponent {
  private readonly target = inject(ActiveExportTargetService).target;
  private readonly targets = computed(() => {
    const target = this.target();
    return target === null ? [] : [target];
  });
}
