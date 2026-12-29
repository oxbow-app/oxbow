import { historyShortcut } from '@history/history-shortcut';
import { SHORTCUT_GROUPS } from '@keyboard-shortcuts/shortcut-groups';
import { Shortcut } from '@keyboard-shortcuts/models/shortcut-group';
import { transposeShortcut } from '@results/grid/transpose-shortcut';

describe('SHORTCUT_GROUPS', () => {
  const find = (action: string): Shortcut | undefined =>
    SHORTCUT_GROUPS.flatMap((group) => group.shortcuts).find((item) => item.action === action);

  it('lists the keys that differ between systems as the code decides them', () => {
    expect(find('History')?.keys).toBe(historyShortcut('macos'));
    expect(find('History')?.pc).toBe(historyShortcut('windows'));
    expect(find('Transpose')?.keys).toBe(transposeShortcut('macos'));
    expect(find('Transpose')?.pc).toBe(transposeShortcut('linux'));
  });

  it('lists the table filter shortcut, the same on every system', () => {
    expect(find('Focus the Table Filter')).toEqual({
      action: 'Focus the Table Filter',
      keys: 'Mod+L',
    });
  });
});
