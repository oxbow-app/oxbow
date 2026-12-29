import { MenuAction } from '@core/ipc/app/menu-action';

/**
 * Every menu action, as a record so the compiler fails when `MenuAction` gains one this list lacks: an action
 * missing here is dropped when its event arrives, and its menu item and shortcut do nothing.
 */
const MENU_ACTIONS: Readonly<Record<MenuAction, true>> = {
  newTab: true,
  openAnything: true,
  openFile: true,
  save: true,
  saveAs: true,
  closeTab: true,
  run: true,
  runAll: true,
  explain: true,
  stop: true,
  transpose: true,
  toggleStructure: true,
  openAgentActivity: true,
  searchData: true,
  backUp: true,
  restore: true,
  openProcesses: true,
  openUsers: true,
  disconnect: true,
  actualSize: true,
  zoomIn: true,
  zoomOut: true,
  quit: true,
  checkForUpdates: true,
  openKeyboardShortcuts: true,
};

/** Narrows a `menu-action` event payload, which arrives untyped from Rust. */
export function isMenuAction(payload: unknown): payload is MenuAction {
  return typeof payload === 'string' && Object.hasOwn(MENU_ACTIONS, payload);
}
