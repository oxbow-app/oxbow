import { Component, computed, input } from '@angular/core';
import { LucideKeyRound } from '@lucide/angular';
import { StructureColumn } from '@structure/ipc/table-structure';
import { ColumnExtraPipe } from '@structure/format/column-extra.pipe';

/**
 * The columns of a table or view: key, name, full type, nullability, default, identity or generation, comment.
 * Extra and Comment show only when some column has one: most tables have neither.
 */
@Component({
  selector: 'app-columns-table',
  imports: [ColumnExtraPipe, LucideKeyRound],
  templateUrl: './columns-table.component.html',
  styleUrl: '../structure-table.css',
})
export class ColumnsTableComponent {
  readonly columns = input.required<readonly StructureColumn[]>();

  private readonly extra = new ColumnExtraPipe();
  private readonly showExtra = computed(() =>
    this.columns().some((column) => this.extra.transform(column) !== ''),
  );
  private readonly showComment = computed(() =>
    this.columns().some((column) => (column.comment ?? '') !== ''),
  );
}
