import { Component, input } from '@angular/core';
import { ConstraintRow } from '@structure/models/constraint-row';

/** Check constraints: name and the expression each one enforces. */
@Component({
  selector: 'app-constraints-table',
  templateUrl: './constraints-table.component.html',
  styleUrl: '../structure-table.css',
})
export class ConstraintsTableComponent {
  readonly constraints = input.required<readonly ConstraintRow[]>();
}
