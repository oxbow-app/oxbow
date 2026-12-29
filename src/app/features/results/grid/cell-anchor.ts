/**
 * A CSS anchor name a popover hangs from, moved from cell to cell. A cell may carry several at once (the editor's
 * and the peek's), so it adds and removes only its own name from the cell's `anchor-name` list.
 */
export class CellAnchor {
  private cell: HTMLElement | undefined;

  constructor(readonly name: string) {}

  /** Moves the name to `cell`, or takes it off the current cell when `undefined`. */
  moveTo(cell: HTMLElement | undefined): void {
    if (this.cell !== undefined) {
      this.setNames(
        this.cell,
        this.namesOf(this.cell).filter((name) => name !== this.name),
      );
    }
    this.cell = cell;
    if (cell !== undefined) {
      this.setNames(cell, [...this.namesOf(cell).filter((name) => name !== this.name), this.name]);
    }
  }

  private namesOf(cell: HTMLElement): string[] {
    const names = cell.style.getPropertyValue('anchor-name');
    return names
      .split(',')
      .map((name) => name.trim())
      .filter((name) => name.startsWith('--'));
  }

  private setNames(cell: HTMLElement, names: string[]): void {
    if (names.length === 0) {
      cell.style.removeProperty('anchor-name');
      return;
    }
    cell.style.setProperty('anchor-name', names.join(', '));
  }
}
