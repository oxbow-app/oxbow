import { DragEntry } from '@shared/folder-list/models/drag-entry';
import { dropPreview } from '@shared/folder-list/drop-preview';
import { DropRow } from '@shared/folder-list/models/drop-target';
import { resolveDrop } from '@shared/folder-list/resolve-drop';

const ROW = 28;
const GAP = 2;

/** Rows 28 high with 2 between them, in this order. */
const stack = (rows: Omit<DropRow, 'top' | 'bottom'>[]): DropRow[] =>
  rows.map((row, index) => ({
    ...row,
    top: index * (ROW + GAP),
    bottom: index * (ROW + GAP) + ROW,
  }));

const c = (id: string): DragEntry => ({ kind: 'item', id });
const g = (id: string): DragEntry => ({ kind: 'group', id });

/** The preview with the pointer at `y`. */
const previewAt = (rows: DropRow[], dragged: DragEntry, y: number) =>
  dropPreview(rows, dragged, resolveDrop(rows, dragged, y, GAP), GAP);

describe('dropPreview', () => {
  // a; group g (open) with b, c; group h (folded); d.
  const rows = stack([
    { isGroup: false, id: 'a', groupId: null, expanded: false }, //  0–28
    { isGroup: true, id: 'g', groupId: null, expanded: true }, //       30–58
    { isGroup: false, id: 'b', groupId: 'g', expanded: false }, //  60–88
    { isGroup: false, id: 'c', groupId: 'g', expanded: false }, //  90–118
    { isGroup: true, id: 'h', groupId: null, expanded: false }, //     120–148
    { isGroup: false, id: 'd', groupId: null, expanded: false }, // 150–178
  ]);

  it('closes the place the row leaves and opens a gap where it lands, indented inside a group', () => {
    // a goes first in g: g moves up into a's place, b and c stay below the gap.
    expect(previewAt(rows, c('a'), 40)).toEqual({
      shifts: { items: { b: 0, c: 0, d: 0 }, groups: { g: -30, h: 0 } },
      gap: { shift: 30, depth: 1, hidden: false },
    });
  });

  it('opens the gap at the end of an open group the row goes into', () => {
    // d goes into g: h moves down to make room after c, and the slot slides up from d's place.
    expect(previewAt(rows, c('d'), 44)).toEqual({
      shifts: { items: { a: 0, b: 0, c: 0 }, groups: { g: 0, h: 30 } },
      gap: { shift: -30, depth: 1, hidden: false },
    });
  });

  it('opens a top-level gap at the end of the list, below a last group', () => {
    const groupLast = stack([
      { isGroup: false, id: 'a', groupId: null, expanded: false },
      { isGroup: true, id: 'g', groupId: null, expanded: true },
      { isGroup: false, id: 'b', groupId: 'g', expanded: false },
    ]);

    expect(previewAt(groupLast, c('a'), 65)).toEqual({
      shifts: { items: { b: -30 }, groups: { g: -30 } },
      gap: { shift: 60, depth: 0, hidden: false },
    });
  });

  it('hides the slot under the header of a folded group the row goes into', () => {
    expect(previewAt(rows, c('a'), 104)).toEqual({
      shifts: { items: { b: -30, c: -30, d: -30 }, groups: { g: -30, h: -30 } },
      gap: { shift: 90, depth: 0, hidden: true },
    });
  });

  it('moves a group with its items, the gap the size of the whole group', () => {
    // g (30–118) goes to the end: h and d move up 90, and the slot ends below d.
    expect(previewAt(rows, g('g'), 300)).toEqual({
      shifts: { items: { a: 0, d: -90 }, groups: { h: -90 } },
      gap: { shift: 60, depth: 0, hidden: false },
    });
  });

  it('leaves everything in place where the row already is, the slot at its own level', () => {
    expect(previewAt(rows, c('b'), 62)).toEqual({
      shifts: { items: {}, groups: {} },
      gap: { shift: 0, depth: 1, hidden: false },
    });
  });
});
