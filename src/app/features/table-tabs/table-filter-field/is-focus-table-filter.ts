import { isOnlyPrimaryModifier } from '@shared/platform/is-only-primary-modifier';
import { Platform } from '@shared/platform/platform';

/** ⌘L on macOS, Ctrl+L elsewhere: the address bar key of browsers, which here goes to the table filter. */
export function isFocusTableFilter(event: KeyboardEvent, platform: Platform): boolean {
  return isOnlyPrimaryModifier(event, platform) && event.key.toLowerCase() === 'l';
}
