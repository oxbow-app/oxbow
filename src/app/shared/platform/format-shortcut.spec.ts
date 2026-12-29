import { formatShortcut } from '@shared/platform/format-shortcut';

describe('formatShortcut', () => {
  it('writes macOS symbols in the ⌃⌥⇧⌘ order', () => {
    expect(formatShortcut('Mod+T', 'macos')).toBe('⌘T');
    expect(formatShortcut('Mod+Shift+Enter', 'macos')).toBe('⇧⌘↵');
    expect(formatShortcut('Shift+Alt+F', 'macos')).toBe('⌥⇧F');
    expect(formatShortcut('Ctrl+Mod+T', 'macos')).toBe('⌃⌘T');
    expect(formatShortcut('Mod+Backspace', 'macos')).toBe('⌘⌫');
  });

  it('writes Ctrl, Alt and Shift by name on Windows and Linux', () => {
    expect(formatShortcut('Mod+T', 'windows')).toBe('Ctrl+T');
    expect(formatShortcut('Mod+Shift+Enter', 'windows')).toBe('Ctrl+Shift+Enter');
    expect(formatShortcut('Alt+Mod+A', 'linux')).toBe('Ctrl+Alt+A');
    expect(formatShortcut('Mod+.', 'windows')).toBe('Ctrl+.');
    expect(formatShortcut('Delete', 'windows')).toBe('Delete');
  });

  it('names Ctrl once when the shortcut also holds the command key', () => {
    expect(formatShortcut('Ctrl+Mod+T', 'windows')).toBe('Ctrl+T');
  });
});
