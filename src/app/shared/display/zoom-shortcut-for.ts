import { Platform } from '@shared/platform/platform';
import { ZoomStep } from './zoom-step';

/**
 * The zoom step a key press stands for: Mod with = or + zooms in (with or without Shift, and the keypad's +), Mod with
 * - zooms out, and Mod+0 goes back to actual size. Other modifiers make it no zoom key.
 */
export function zoomShortcutFor(event: KeyboardEvent, platform: Platform): ZoomStep | null {
  const command = platform === 'macos' ? event.metaKey : event.ctrlKey;
  const other = platform === 'macos' ? event.ctrlKey : event.metaKey;
  if (!command || other || event.altKey) {
    return null;
  }
  if (event.key === '=' || event.key === '+') {
    return 'zoomIn';
  }
  if (event.shiftKey) {
    return null;
  }
  if (event.key === '-') {
    return 'zoomOut';
  }
  return event.key === '0' ? 'actualSize' : null;
}
