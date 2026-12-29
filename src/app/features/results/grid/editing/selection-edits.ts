import { CellAssignment } from '@row-edits/models/cell-assignment';
import { nullAssignments } from '@results/grid/editing/null-assignments';
import { CellRange } from '@results/grid/selection/models/cell-range';
import { SelectionEditSources } from '@results/grid/editing/models/selection-edit-sources';

/**
 * The edits that apply to every selected cell or row at once: Set to NULL, Set to Default and Delete Row. Each
 * returns `false` when it did not apply (the grid cannot change now, or nothing is selected).
 */
export class SelectionEdits {
  constructor(private readonly sources: SelectionEditSources) {}

  /** Whether some selected cell can be set to NULL. */
  canSetNull(range: CellRange): boolean {
    return nullAssignments(range, this.sources.columns()).length > 0;
  }

  /** Whether some row of the selection can take its column defaults (one not marked for delete). */
  canSetDefault(range: CellRange): boolean {
    for (let row = range.top; row <= range.bottom; row++) {
      if (this.sources.buffer.canSetDefault(row)) {
        return true;
      }
    }
    return false;
  }

  setNull(): boolean {
    const range = this.editableRange();
    if (range === null) {
      return false;
    }
    this.sources.buffer.setCells(nullAssignments(range, this.sources.columns()));
    return true;
  }

  /**
   * Puts the selected cells back to their column default: inserted rows leave them out, existing rows set
   * them to `DEFAULT`. Rows marked for delete are left alone.
   */
  setDefault(): boolean {
    const range = this.editableRange();
    if (range === null || !this.canSetDefault(range)) {
      return false;
    }
    const assignments: CellAssignment[] = [];
    for (let row = range.top; row <= range.bottom; row++) {
      for (let col = range.left; col <= range.right; col++) {
        assignments.push({ row, col, cell: undefined });
      }
    }
    this.sources.buffer.setCells(assignments);
    return true;
  }

  /** Marks the selected rows for delete, or unmarks them. */
  toggleDelete(): boolean {
    const range = this.editableRange();
    if (range === null) {
      return false;
    }
    const rows = Array.from({ length: range.bottom - range.top + 1 }, (_, i) => range.top + i);
    this.sources.buffer.toggleDeleted(rows);
    return true;
  }

  private editableRange(): CellRange | null {
    return this.sources.canChange() ? this.sources.range() : null;
  }
}
