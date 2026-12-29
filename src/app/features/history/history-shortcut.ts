import { Platform } from '@shared/platform/platform';

/**
 * The History popover's shortcut (as in `formatShortcut`): ⌘Y on macOS, like Safari's history (⌘H hides the
 * app there). Windows and Linux use Ctrl+H, the browsers' history key, since Ctrl+Y is Redo on those systems.
 */
export function historyShortcut(platform: Platform): string {
  return platform === 'macos' ? 'Mod+Y' : 'Mod+H';
}
