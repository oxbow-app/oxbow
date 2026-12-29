import { historyShortcut } from '@history/history-shortcut';
import { matchesShortcut } from '@shared/platform/matches-shortcut';

const press = (key: string, init: KeyboardEventInit) =>
  new KeyboardEvent('keydown', { key, ...init });

describe('historyShortcut', () => {
  it('is ⌘Y on macOS', () => {
    expect(matchesShortcut(press('y', { metaKey: true }), historyShortcut('macos'), 'macos')).toBe(
      true,
    );
  });

  it('is Ctrl+H on Windows and Linux, leaving Ctrl+Y to Redo', () => {
    expect(
      matchesShortcut(press('h', { ctrlKey: true }), historyShortcut('windows'), 'windows'),
    ).toBe(true);
    expect(matchesShortcut(press('y', { ctrlKey: true }), historyShortcut('linux'), 'linux')).toBe(
      false,
    );
  });
});
