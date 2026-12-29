import { menuShortcutFor } from './menu-shortcut-for';

const press = (key: string, init: KeyboardEventInit) =>
  new KeyboardEvent('keydown', { key, ...init });

describe('menuShortcutFor', () => {
  it('handles only Transpose and Settings on macOS, where the menu bar takes the rest', () => {
    expect(menuShortcutFor(press('t', { metaKey: true, ctrlKey: true }), 'macos')).toBe(
      'transpose',
    );
    expect(menuShortcutFor(press('Enter', { metaKey: true }), 'macos')).toBeNull();
    expect(menuShortcutFor(press(',', { metaKey: true }), 'macos')).toBe('openSettings');
  });

  it('handles every menu shortcut on Windows and Linux, where the menu is a popup', () => {
    expect(menuShortcutFor(press('T', { ctrlKey: true, shiftKey: true }), 'windows')).toBe(
      'transpose',
    );
    expect(menuShortcutFor(press('Enter', { ctrlKey: true }), 'windows')).toBe('run');
    expect(menuShortcutFor(press('Enter', { ctrlKey: true, shiftKey: true }), 'windows')).toBe(
      'runAll',
    );
    expect(menuShortcutFor(press('.', { ctrlKey: true }), 'linux')).toBe('stop');
    expect(menuShortcutFor(press('a', { ctrlKey: true, altKey: true }), 'windows')).toBe(
      'openAgentActivity',
    );
    expect(menuShortcutFor(press('s', { ctrlKey: true, altKey: true }), 'windows')).toBe(
      'toggleStructure',
    );
    expect(menuShortcutFor(press(',', { ctrlKey: true }), 'windows')).toBe('openSettings');
    expect(menuShortcutFor(press('H', { ctrlKey: true, shiftKey: true }), 'linux')).toBe(
      'openKeyboardShortcuts',
    );
    expect(menuShortcutFor(press('F', { ctrlKey: true, shiftKey: true }), 'windows')).toBe(
      'searchData',
    );
    expect(menuShortcutFor(press('t', { ctrlKey: true }), 'windows')).toBeNull();
  });
});
