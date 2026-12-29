import { Platform } from '@shared/platform/platform';

/** Modifiers in the order each platform writes them: ⌃⌥⇧⌘ on macOS, Ctrl+Alt+Shift elsewhere. */
const MAC_ORDER = ['Ctrl', 'Alt', 'Shift', 'Mod'] as const;
const PC_ORDER = ['Ctrl', 'Mod', 'Alt', 'Shift'] as const;

const MAC_SYMBOLS: Readonly<Record<string, string>> = {
  Ctrl: '⌃',
  Alt: '⌥',
  Shift: '⇧',
  Mod: '⌘',
  Enter: '↵',
  Backspace: '⌫',
  Delete: '⌦',
};

/**
 * Writes a shortcut the way the platform shows it. `shortcut` names modifiers and one key joined by `+`, with
 * `Mod` for the command key: `Mod+Shift+Enter` is `⇧⌘↵` on macOS and `Ctrl+Shift+Enter` on Windows and Linux.
 */
export function formatShortcut(shortcut: string, platform: Platform): string {
  const parts = shortcut.split('+');
  const key = parts[parts.length - 1];
  const modifiers = parts.slice(0, -1);
  if (platform === 'macos') {
    const held = MAC_ORDER.filter((modifier) => modifiers.includes(modifier));
    return [...held, key].map((part) => MAC_SYMBOLS[part] ?? part).join('');
  }
  const held = PC_ORDER.filter((modifier) => modifiers.includes(modifier));
  const names = held.map((modifier) => (modifier === 'Mod' ? 'Ctrl' : modifier));
  return [...new Set(names), key].join('+');
}
