import { matchesShortcut } from '@shared/platform/matches-shortcut';

const press = (key: string, init: KeyboardEventInit = {}) =>
  new KeyboardEvent('keydown', { key, ...init });

describe('matchesShortcut', () => {
  it('reads Mod as ⌘ on macOS and as Ctrl elsewhere', () => {
    expect(matchesShortcut(press('Enter', { metaKey: true }), 'Mod+Enter', 'macos')).toBe(true);
    expect(matchesShortcut(press('Enter', { ctrlKey: true }), 'Mod+Enter', 'macos')).toBe(false);
    expect(matchesShortcut(press('Enter', { ctrlKey: true }), 'Mod+Enter', 'windows')).toBe(true);
    expect(matchesShortcut(press('Enter', { metaKey: true }), 'Mod+Enter', 'linux')).toBe(false);
  });

  it('needs exactly the modifiers of the shortcut', () => {
    expect(
      matchesShortcut(press('Enter', { ctrlKey: true, shiftKey: true }), 'Mod+Enter', 'windows'),
    ).toBe(false);
    expect(
      matchesShortcut(press('t', { metaKey: true, ctrlKey: true }), 'Ctrl+Mod+T', 'macos'),
    ).toBe(true);
  });

  it('matches a letter by its physical key when Option changes the character', () => {
    expect(
      matchesShortcut(
        press('å', { code: 'KeyA', metaKey: true, altKey: true }),
        'Alt+Mod+A',
        'macos',
      ),
    ).toBe(true);
  });

  it('matches , and . by their physical keys too', () => {
    expect(matchesShortcut(press(',', { code: 'Comma', metaKey: true }), 'Mod+,', 'macos')).toBe(
      true,
    );
    expect(matchesShortcut(press('', { code: 'Comma', metaKey: true }), 'Mod+,', 'macos')).toBe(
      true,
    );
    expect(
      matchesShortcut(press('Unidentified', { code: 'Period', ctrlKey: true }), 'Mod+.', 'windows'),
    ).toBe(true);
    expect(matchesShortcut(press('m', { code: 'KeyM', metaKey: true }), 'Mod+,', 'macos')).toBe(
      false,
    );
  });
});
