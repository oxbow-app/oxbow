import { transposeShortcut } from '@results/grid/transpose-shortcut';
import { matchesShortcut } from '@shared/platform/matches-shortcut';
import { Platform } from '@shared/platform/platform';
import { MenuShortcut } from '@app-menu/models/menu-shortcut';

/** Settings…, handled by the page on every platform (see `menuShortcutFor`). */
const SETTINGS_SHORTCUT = 'Mod+,';

/**
 * Menu shortcuts the native menu cannot take on Windows and Linux: there the menu is a popup opened from the
 * ≡ button, and a popup's accelerators are never registered. Tab shortcuts are the shell's on every platform.
 */
const POPUP_MENU_SHORTCUTS: readonly (readonly [string, MenuShortcut])[] = [
  ['Mod+O', 'openFile'],
  ['Mod+P', 'openAnything'],
  ['Mod+Shift+F', 'searchData'],
  ['Mod+Shift+S', 'saveAs'],
  ['Mod+Enter', 'run'],
  ['Mod+Shift+Enter', 'runAll'],
  ['Mod+E', 'explain'],
  ['Mod+.', 'stop'],
  ['Alt+Mod+S', 'toggleStructure'],
  ['Alt+Mod+A', 'openAgentActivity'],
  ['Mod+Shift+H', 'openKeyboardShortcuts'],
];

/**
 * The menu item a key press stands for, when the webview handles it itself. The page sees the key first, and a
 * key it handles (`preventDefault`) does not reach the native menu, so it acts once. On macOS that is ⌃⌘T for
 * Transpose and ⌘, for Settings: ⌘, never reached the menu bar while the SQL editor had focus, so the page opens
 * Settings itself wherever focus is. The menu bar takes the others. On Windows and Linux it is every menu
 * shortcut the shell and the SQL editor do not handle (Open…, Open Anything…, Search Data…, Save As…, Run, Run All, Explain
 * and Stop outside the editor, Transpose, Table Structure, Agent Activity, Settings, Keyboard Shortcuts).
 */
export function menuShortcutFor(event: KeyboardEvent, platform: Platform): MenuShortcut | null {
  if (matchesShortcut(event, transposeShortcut(platform), platform)) {
    return 'transpose';
  }
  if (matchesShortcut(event, SETTINGS_SHORTCUT, platform)) {
    return 'openSettings';
  }
  if (platform === 'macos') {
    return null;
  }
  const match = POPUP_MENU_SHORTCUTS.find(([shortcut]) =>
    matchesShortcut(event, shortcut, platform),
  );
  return match?.[1] ?? null;
}
