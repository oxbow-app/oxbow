import { DropTarget } from '@shared/folder-list/models/drop-target';
import { ListMove } from '@shared/folder-list/models/list-move';
import { sortedDrop } from './sorted-drop';

const move = (groupId: string | null): ListMove => ({
  kind: 'item',
  placement: { id: 'a', groupId, index: 2 },
});
const between = (groupId: string | null): DropTarget => ({
  kind: 'between',
  move: move(groupId),
  gap: { top: 30, depth: 0 },
});

describe('sortedDrop', () => {
  it('goes into another group without opening a gap', () => {
    expect(sortedDrop(between('g'), null)).toEqual({
      kind: 'into',
      groupId: 'g',
      move: move('g'),
      gap: null,
    });
  });

  it('goes out of its group over the rest of the list', () => {
    expect(sortedDrop(between(null), 'g')).toEqual({ kind: 'out', move: move(null), gap: null });
  });

  it('is nowhere when only the place would change, or for a group', () => {
    expect(sortedDrop(between('g'), 'g')).toBeNull();
    expect(sortedDrop(between(null), null)).toBeNull();
    const group: ListMove = { kind: 'group', placement: { id: 'g', to: 1 } };
    expect(
      sortedDrop({ kind: 'between', move: group, gap: { top: 0, depth: 0 } }, null),
    ).toBeNull();
  });
});
