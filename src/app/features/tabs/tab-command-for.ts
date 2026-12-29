import { isOnlyPrimaryModifier } from '@shared/platform/is-only-primary-modifier';
import { Platform } from '@shared/platform/platform';
import { TabCommand } from '@tabs/models/tab-command';

/**
 * Maps ⌘T, ⌘W and ⌘1–9 (Ctrl on Windows and Linux) to a tab command; null for any other key, or with another
 * modifier held.
 */
export function tabCommandFor(event: KeyboardEvent, platform: Platform): TabCommand | null {
  if (!isOnlyPrimaryModifier(event, platform)) {
    return null;
  }
  const key = event.key.toLowerCase();
  if (key === 't') {
    return { kind: 'new' };
  }
  if (key === 'w') {
    return { kind: 'closeActive' };
  }
  if (/^[1-9]$/.test(key)) {
    return { kind: 'select', position: Number(key) };
  }
  return null;
}
