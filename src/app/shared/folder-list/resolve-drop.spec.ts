import { DragEntry } from '@shared/folder-list/models/drag-entry';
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

describe('resolveDrop', () => {
  // a; group g (open) with b, c; group h (folded); d. The pointer is read against the list without the dragged
  // row, so with a dragged, everything below it lies 30 higher.
  const rows = stack([
    { isGroup: false, id: 'a', groupId: null, expanded: false }, //  0–28
    { isGroup: true, id: 'g', groupId: null, expanded: true }, //       30–58
    { isGroup: false, id: 'b', groupId: 'g', expanded: false }, //  60–88
    { isGroup: false, id: 'c', groupId: 'g', expanded: false }, //  90–118
    { isGroup: true, id: 'h', groupId: null, expanded: false }, //     120–148
    { isGroup: false, id: 'd', groupId: null, expanded: false }, // 150–178
  ]);

  describe('an item', () => {
    it('goes into a group dropped on the middle of its header, with a gap after an open group’s last row', () => {
      expect(resolveDrop(rows, c('d'), 44, GAP)).toEqual({
        kind: 'into',
        groupId: 'g',
        move: {
          kind: 'item',
          placement: { id: 'd', groupId: 'g', index: Number.MAX_SAFE_INTEGER },
        },
        gap: { top: 120, depth: 1 },
      });
    });

    it('goes into a folded group with no gap, the header alone showing it', () => {
      // Without a, h lies at 90–118.
      expect(resolveDrop(rows, c('a'), 104, GAP)).toMatchObject({
        kind: 'into',
        groupId: 'h',
        gap: null,
      });
    });

    it('lands before a group on the top edge of its header, at the top level', () => {
      expect(resolveDrop(rows, c('d'), 31, GAP)).toEqual({
        kind: 'between',
        move: { kind: 'item', placement: { id: 'd', groupId: null, index: 1 } },
        gap: { top: 30, depth: 0 },
      });
    });

    it('lands first in an open group on the bottom edge of its header', () => {
      expect(resolveDrop(rows, c('d'), 57, GAP)).toEqual({
        kind: 'between',
        move: { kind: 'item', placement: { id: 'd', groupId: 'g', index: 0 } },
        gap: { top: 60, depth: 1 },
      });
    });

    it('lands after a folded group on the bottom edge of its header', () => {
      expect(resolveDrop(rows, c('a'), 117, GAP)).toEqual({
        kind: 'between',
        move: { kind: 'item', placement: { id: 'a', groupId: null, index: 2 } },
        gap: { top: 120, depth: 0 },
      });
    });

    it('lands between the items of a group, indented', () => {
      // Without a: g 0–28, b 30–58, c 60–88.
      expect(resolveDrop(rows, c('a'), 40, GAP)).toEqual({
        kind: 'between',
        move: { kind: 'item', placement: { id: 'a', groupId: 'g', index: 0 } },
        gap: { top: 30, depth: 1 },
      });
      expect(resolveDrop(rows, c('a'), 50, GAP)).toMatchObject({
        move: { placement: { groupId: 'g', index: 1 } },
        gap: { top: 60, depth: 1 },
      });
    });

    it('lands between top-level rows, counting the places without itself', () => {
      // Without a, d lies at 120–148.
      expect(resolveDrop(rows, c('a'), 125, GAP)).toEqual({
        kind: 'between',
        move: { kind: 'item', placement: { id: 'a', groupId: null, index: 2 } },
        gap: { top: 120, depth: 0 },
      });
    });

    it('counts a gap between rows as the lower part of the row above', () => {
      expect(resolveDrop(rows, c('d'), 29, GAP)).toMatchObject({
        move: { placement: { groupId: null, index: 1 } },
        gap: { top: 30, depth: 0 },
      });
    });

    it('goes to the end of the top level, outside any group, below the last row', () => {
      expect(resolveDrop(rows, c('b'), 400, GAP)).toEqual({
        kind: 'between',
        move: { kind: 'item', placement: { id: 'b', groupId: null, index: 4 } },
        gap: { top: 150, depth: 0 },
      });
    });

    it('reaches the end of the top level even when a group is last', () => {
      const groupLast = stack([
        { isGroup: false, id: 'a', groupId: null, expanded: false },
        { isGroup: true, id: 'g', groupId: null, expanded: true },
        { isGroup: false, id: 'b', groupId: 'g', expanded: false },
      ]);

      // Without a: g 0–28, b 30–58.
      expect(resolveDrop(groupLast, c('a'), 55, GAP)).toMatchObject({
        move: { placement: { groupId: 'g', index: 1 } },
        gap: { top: 60, depth: 1 },
      });
      expect(resolveDrop(groupLast, c('a'), 65, GAP)).toMatchObject({
        move: { placement: { groupId: null, index: 1 } },
        gap: { top: 60, depth: 0 },
      });
    });
  });

  describe('a group', () => {
    it('lands before or after a whole group, never inside it', () => {
      // Without h, d lies at 120–148.
      expect(resolveDrop(rows, g('h'), 65, GAP)).toEqual({
        kind: 'between',
        move: { kind: 'group', placement: { id: 'h', to: 1 } },
        gap: { top: 30, depth: 0 },
      });
      expect(resolveDrop(rows, g('h'), 140, GAP)).toEqual({
        kind: 'between',
        move: { kind: 'group', placement: { id: 'h', to: 3 } },
        gap: { top: 150, depth: 0 },
      });
    });

    it('takes its items along and does not go into a group dropped on its header', () => {
      // Without g and its items: a 0–28, h 30–58, d 60–88.
      expect(resolveDrop(rows, g('g'), 50, GAP)).toEqual({
        kind: 'between',
        move: { kind: 'group', placement: { id: 'g', to: 2 } },
        gap: { top: 60, depth: 0 },
      });
    });

    it('goes to the end of the top level below the last row', () => {
      expect(resolveDrop(rows, g('g'), 300, GAP)).toEqual({
        kind: 'between',
        move: { kind: 'group', placement: { id: 'g', to: 3 } },
        gap: { top: 90, depth: 0 },
      });
    });
  });

  it('is nothing where the row already is, or with no other rows', () => {
    expect(resolveDrop(rows, c('a'), 2, GAP)).toBeNull();
    expect(resolveDrop(rows, c('b'), 62, GAP)).toBeNull();
    expect(resolveDrop(rows, g('h'), 100, GAP)).toBeNull();
    expect(resolveDrop(rows.slice(0, 1), c('a'), 10, GAP)).toBeNull();
    expect(resolveDrop([], c('a'), 10, GAP)).toBeNull();
  });
});
