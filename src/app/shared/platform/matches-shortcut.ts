import { Platform } from '@shared/platform/platform';

/** The physical keys of the punctuation that shortcuts use, for a press whose character differs. */
const PUNCTUATION_CODES: Readonly<Record<string, string>> = { ',': 'Comma', '.': 'Period' };

/**
 * Whether a key press is `shortcut`, written as in `formatShortcut` (`Mod+Shift+Enter`), with exactly those
 * modifiers held. Letters, `,` and `.` also match by physical key, since the character a key press reports can
 * differ from the key's (⌥⌘A types `å` on macOS).
 */
export function matchesShortcut(
  event: KeyboardEvent,
  shortcut: string,
  platform: Platform,
): boolean {
  const parts = shortcut.split('+');
  const key = parts[parts.length - 1];
  const modifiers = parts.slice(0, -1);
  const command = modifiers.includes('Mod');
  const control = modifiers.includes('Ctrl');
  const wantsMeta = platform === 'macos' && command;
  const wantsCtrl = control || (platform !== 'macos' && command);
  if (
    event.metaKey !== wantsMeta ||
    event.ctrlKey !== wantsCtrl ||
    event.altKey !== modifiers.includes('Alt') ||
    event.shiftKey !== modifiers.includes('Shift')
  ) {
    return false;
  }
  if (event.key.toLowerCase() === key.toLowerCase()) {
    return true;
  }
  if (/^[A-Z]$/i.test(key)) {
    return event.code === `Key${key.toUpperCase()}`;
  }
  return PUNCTUATION_CODES[key] !== undefined && event.code === PUNCTUATION_CODES[key];
}
