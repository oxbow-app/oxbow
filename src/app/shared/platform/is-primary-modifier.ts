import { Platform } from '@shared/platform/platform';

/** Whether the platform's command key is held: ⌘ on macOS, Ctrl on Windows and Linux. */
export function isPrimaryModifier(event: KeyboardEvent | MouseEvent, platform: Platform): boolean {
  return platform === 'macos' ? event.metaKey : event.ctrlKey;
}
