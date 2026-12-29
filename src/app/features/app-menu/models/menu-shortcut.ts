import { MenuAction } from '@core/ipc/app/menu-action';

/** What a menu shortcut handled in the page does: a menu action, or opening Settings (Rust's own item). */
export type MenuShortcut = MenuAction | 'openSettings';
