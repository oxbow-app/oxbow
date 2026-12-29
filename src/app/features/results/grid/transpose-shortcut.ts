import { Platform } from '@shared/platform/platform';

/**
 * Transpose's shortcut (as in `formatShortcut`): ⌃⌘T on macOS, like the menu bar item. Windows and Linux have
 * no ⌘ to pair with Ctrl, so there it is Ctrl+Shift+T.
 */
export function transposeShortcut(platform: Platform): string {
  return platform === 'macos' ? 'Ctrl+Mod+T' : 'Mod+Shift+T';
}
