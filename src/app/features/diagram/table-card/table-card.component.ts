import { Component, input } from '@angular/core';
import { LucideEye, LucideKeyRound, LucideLink, LucideTable2 } from '@lucide/angular';
import { DiagramTable } from '@diagram/ipc/schema-diagram';
import { StructureColumn } from '@structure/ipc/table-structure';
import { DIAGRAM_METRICS } from '@diagram/geometry/diagram-metrics';
import { ChangeMark } from '@diagram/models/change-mark';
import { TableBox } from '@diagram/models/table-box';

/**
 * One table's card in the diagram: its name, then a row per column with a key or link icon and the type.
 * Positioned by `box`; the canvas handles the pointer (the header is what drags the card). A table or column
 * a pending schema change touches takes the grid's edit colors: new, edited or about to be dropped. When the
 * table can be edited, each column row has a handle on the right edge to drag a foreign key from.
 */
@Component({
  selector: 'app-table-card',
  imports: [LucideEye, LucideKeyRound, LucideLink, LucideTable2],
  templateUrl: './table-card.component.html',
  styleUrl: './table-card.component.css',
  host: {
    role: 'group',
    '[attr.aria-label]': 'table().name',
    '[attr.data-table]': 'table().name',
    '[class.selected]': 'selected()',
    '[class.dimmed]': 'dimmed()',
    '[class.matched]': 'matched()',
    '[class.added]': 'mark() === "added"',
    '[class.edited]': 'mark() === "edited"',
    '[class.dropped]': 'mark() === "dropped"',
    '[style.transform]': '"translate(" + box().x + "px, " + box().y + "px)"',
    '[style.width.px]': 'box().width',
    '[style.height.px]': 'box().height',
  },
})
export class TableCardComponent {
  readonly table = input.required<DiagramTable>();
  readonly columns = input.required<readonly StructureColumn[]>();
  readonly box = input.required<TableBox>();
  /** The columns that belong to a foreign key of this table. */
  readonly foreign = input<ReadonlySet<string>>(new Set());
  readonly selected = input(false);
  /** The filter is on and this table does not match it. */
  readonly dimmed = input(false);
  /** The filter is on and this table matches it. */
  readonly matched = input(false);
  /** How a pending change touches the table; null when none does. */
  readonly mark = input<ChangeMark | null>(null);
  /** How pending changes touch its columns, by column name. */
  readonly columnMarks = input<ReadonlyMap<string, ChangeMark>>(new Map());
  /** Whether its columns show the handle that starts a foreign key. */
  readonly linkable = input(false);
  /** The column a foreign key being dragged would reference, highlighted. */
  readonly linkTarget = input<string | null>(null);

  private readonly metrics = DIAGRAM_METRICS;
}
