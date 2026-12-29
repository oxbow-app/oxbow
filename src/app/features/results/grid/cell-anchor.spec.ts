import { CellAnchor } from '@results/grid/cell-anchor';

describe('CellAnchor', () => {
  const names = (cell: HTMLElement) => cell.style.getPropertyValue('anchor-name');

  it('moves its name from one cell to the next', () => {
    const first = document.createElement('td');
    const second = document.createElement('td');
    const anchor = new CellAnchor('--editor');

    anchor.moveTo(first);
    anchor.moveTo(second);

    expect(names(first)).toBe('');
    expect(names(second)).toBe('--editor');
  });

  it('shares a cell with another anchor without taking its name off', () => {
    const cell = document.createElement('td');
    const editor = new CellAnchor('--editor');
    const peek = new CellAnchor('--peek');

    editor.moveTo(cell);
    peek.moveTo(cell);
    expect(names(cell)).toBe('--editor, --peek');

    peek.moveTo(undefined);
    expect(names(cell)).toBe('--editor');
  });
});
