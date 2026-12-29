import { Component, inject, input } from '@angular/core';
import { ForeignKey } from '@structure/ipc/table-structure';
import { TabsService } from '@tabs/tabs.service';
import { ColumnListPipe } from '@structure/format/column-list.pipe';
import { ReferentialActionPipe } from '@structure/format/referential-action.pipe';

/**
 * Foreign keys, from either end. `outgoing` lists this table's keys and links to the referenced table;
 * `incoming` (Referenced By) lists other tables' keys and links to the referencing table. A link opens, or
 * selects, that table's tab.
 */
@Component({
  selector: 'app-keys-table',
  imports: [ColumnListPipe, ReferentialActionPipe],
  templateUrl: './keys-table.component.html',
  styleUrl: '../structure-table.css',
})
export class KeysTableComponent {
  private readonly tabs = inject(TabsService);

  readonly keys = input.required<readonly ForeignKey[]>();
  readonly direction = input.required<'outgoing' | 'incoming'>();

  private open(schema: string, table: string): void {
    this.tabs.openTable({ schema, table });
  }
}
