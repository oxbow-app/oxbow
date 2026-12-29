import { isPrimaryModifier } from '@shared/platform/is-primary-modifier';
import { Platform } from '@shared/platform/platform';

/** Whether the platform's command key is the only modifier held (⌘T on macOS, Ctrl+T elsewhere). */
export function isOnlyPrimaryModifier(event: KeyboardEvent, platform: Platform): boolean {
  const otherCommandKey = platform === 'macos' ? event.ctrlKey : event.metaKey;
  return isPrimaryModifier(event, platform) && !otherCommandKey && !event.shiftKey && !event.altKey;
}
