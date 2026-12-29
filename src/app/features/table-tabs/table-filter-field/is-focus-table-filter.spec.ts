import { isFocusTableFilter } from './is-focus-table-filter';

const press = (init: KeyboardEventInit) => new KeyboardEvent('keydown', init);

describe('isFocusTableFilter', () => {
  it('is ⌘L on macOS and Ctrl+L elsewhere', () => {
    expect(isFocusTableFilter(press({ key: 'l', metaKey: true }), 'macos')).toBe(true);
    expect(isFocusTableFilter(press({ key: 'L', metaKey: true }), 'macos')).toBe(true);
    expect(isFocusTableFilter(press({ key: 'l', ctrlKey: true }), 'windows')).toBe(true);
    expect(isFocusTableFilter(press({ key: 'l', ctrlKey: true }), 'linux')).toBe(true);
  });

  it('ignores other keys, other modifiers and the wrong command key', () => {
    expect(isFocusTableFilter(press({ key: 'f', metaKey: true }), 'macos')).toBe(false);
    expect(isFocusTableFilter(press({ key: 'l' }), 'macos')).toBe(false);
    expect(isFocusTableFilter(press({ key: 'l', metaKey: true, shiftKey: true }), 'macos')).toBe(
      false,
    );
    expect(isFocusTableFilter(press({ key: 'l', ctrlKey: true }), 'macos')).toBe(false);
  });
});
