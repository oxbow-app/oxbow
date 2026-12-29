import { Component, computed, input } from '@angular/core';
import { LucideCheck, LucideKeyRound } from '@lucide/angular';
import { TableIndex } from '@structure/ipc/table-structure';
import { ColumnListPipe } from '@structure/format/column-list.pipe';

/** Every index: name, key columns in order, uniqueness, access method and, for a partial index, its condition. */
@Component({
  selector: 'app-indexes-table',
  imports: [ColumnListPipe, LucideCheck, LucideKeyRound],
  templateUrl: './indexes-table.component.html',
  styleUrl: '../structure-table.css',
})
export class IndexesTableComponent {
  readonly indexes = input.required<readonly TableIndex[]>();

  /** Condition shows only when some index is partial. */
  private readonly showCondition = computed(() =>
    this.indexes().some((index) => (index.predicate ?? '') !== ''),
  );
}
