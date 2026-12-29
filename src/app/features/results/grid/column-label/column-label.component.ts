import { Component, input } from '@angular/core';
import { LucideKeyRound } from '@lucide/angular';
import { ColumnMeta } from '@core/ipc/common/column-meta';

/**
 * A column's label in the grid: a key icon on primary keys, the name and the type name in faint text. The
 * normal grid shows it in the header row, the transposed grid in the first column.
 */
@Component({
  selector: 'app-column-label',
  imports: [LucideKeyRound],
  templateUrl: './column-label.component.html',
  styleUrl: './column-label.component.css',
})
export class ColumnLabelComponent {
  readonly column = input.required<ColumnMeta>();
}
