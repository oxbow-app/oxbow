import { GridCommand } from '@results/grid/keyboard/models/grid-command';
import { isPrimaryModifier } from '@shared/platform/is-primary-modifier';
import { Platform } from '@shared/platform/platform';

/**
 * The grid's commands on character keys: row and column selection, ⌘A, ⌘C, ⌘J to find a column, ⌘I to peek
 * at the row a foreign key cell points at (Ctrl on Windows and Linux), and typing to start an edit.
 */
export function shortcutCommand(event: KeyboardEvent, platform: Platform): GridCommand | null {
  if (event.key === ' ' && event.shiftKey && !event.metaKey && !event.ctrlKey) {
    return { kind: 'selectRow' };
  }
  if (event.key === ' ' && event.ctrlKey && !event.metaKey) {
    return { kind: 'selectColumn' };
  }
  const key = event.key.toLowerCase();
  const command = isPrimaryModifier(event, platform);
  if (command && !event.altKey && key === 'a') {
    return { kind: 'selectAll' };
  }
  if (command && !event.altKey && key === 'c') {
    return { kind: 'copy' };
  }
  if (command && !event.altKey && !event.shiftKey && key === 'j') {
    return { kind: 'findColumn' };
  }
  if (command && !event.altKey && !event.shiftKey && key === 'i') {
    return { kind: 'peek' };
  }
  if (event.key.length === 1 && !event.metaKey && !event.ctrlKey && !event.isComposing) {
    return { kind: 'type', text: event.key };
  }
  return null;
}
