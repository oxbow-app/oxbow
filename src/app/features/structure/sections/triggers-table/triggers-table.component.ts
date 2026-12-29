import { Component, inject, input } from '@angular/core';
import { LucideSquarePen } from '@lucide/angular';
import { TableRef } from '@core/ipc/common/table-ref';
import { TableTrigger } from '@structure/ipc/table-structure';
import { TriggerEventsPipe } from '@structure/format/trigger-events.pipe';
import { TriggerTimingPipe } from '@structure/format/trigger-timing.pipe';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { TabsService } from '@tabs/tabs.service';

/**
 * Triggers: name, when they fire, on which events, and whether per row or per statement. Each row opens its
 * trigger in a definition tab, where it can be edited.
 */
@Component({
  selector: 'app-triggers-table',
  imports: [IconButtonComponent, LucideSquarePen, TriggerEventsPipe, TriggerTimingPipe],
  templateUrl: './triggers-table.component.html',
  styleUrls: ['../structure-table.css', './triggers-table.component.css'],
})
export class TriggersTableComponent {
  private readonly tabs = inject(TabsService);

  readonly triggers = input.required<readonly TableTrigger[]>();
  /** The table the triggers belong to. */
  readonly table = input.required<TableRef>();

  private open(trigger: TableTrigger): void {
    const { schema, table } = this.table();
    if (schema === null) {
      return;
    }
    this.tabs.openDefinition({ schema, ref: { kind: 'trigger', name: trigger.name, table } });
  }
}
