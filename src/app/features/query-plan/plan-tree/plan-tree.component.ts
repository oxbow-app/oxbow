import { NgTemplateOutlet } from '@angular/common';
import { Component, computed, input, signal } from '@angular/core';
import { Tree, TreeItem, TreeItemGroup } from '@angular/aria/tree';
import { LucideChevronDown, LucideTriangleAlert } from '@lucide/angular';
import { PlanNode } from '@query-plan/ipc/query-plan';
import { hasMeasures } from './has-measures';
import { toPlanRow } from './to-plan-row';

/** The number columns after the share: estimated rows and cost, plus rows, time and loops once the statement ran. */
const ESTIMATED_COLUMNS = 2;
const ANALYZED_COLUMNS = 5;

/**
 * A plan as a tree, on Angular Aria's tree: each step with its table, index and conditions, a bar for its
 * share of the statement's cost (time once the statement ran) and its rows, cost and time in columns.
 * What is expensive is said under the step. A plan without numbers (SQLite) shows the steps alone.
 */
@Component({
  selector: 'app-plan-tree',
  imports: [
    NgTemplateOutlet,
    Tree,
    TreeItem,
    TreeItemGroup,
    LucideChevronDown,
    LucideTriangleAlert,
  ],
  templateUrl: './plan-tree.component.html',
  styleUrl: './plan-tree.component.css',
  host: {
    '[class.measured]': 'measured()',
    '[style.--plan-numbers]': 'numberColumns()',
  },
})
export class PlanTreeComponent {
  readonly root = input.required<PlanNode>();
  /** The statement ran: the steps have real rows, times and loops. */
  readonly analyzed = input(false);

  /** The steps whose inputs are hidden. */
  private readonly collapsed = signal<ReadonlySet<number>>(new Set());
  private readonly rows = computed(() => [toPlanRow(this.root(), this.collapsed())]);
  /** Whether the engine reports any rows or costs; without them only the steps show. */
  private readonly measured = computed(() => hasMeasures(this.root()));
  private readonly numberColumns = computed(() =>
    this.analyzed() ? ANALYZED_COLUMNS : ESTIMATED_COLUMNS,
  );
  private readonly shareHeading = computed(() => (this.analyzed() ? 'Time Share' : 'Cost Share'));

  private setExpanded(id: number, expanded: boolean): void {
    this.collapsed.update((collapsed) => {
      const next = new Set(collapsed);
      if (expanded) {
        next.delete(id);
      } else {
        next.add(id);
      }
      return next;
    });
  }
}
